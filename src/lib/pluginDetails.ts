import type {Call, Resource, ServerScope} from './serverDetails';
import type {InstalledPlugin, PluginPlan, PluginUpdate} from './types';

type PluginList = Resource<InstalledPlugin[]>;
type UpdateList = Resource<PluginUpdate[]>;
type Plan = Resource<PluginPlan>;
type Detail = {scope:ServerScope|null;list:PluginList};
type Snapshot = {scope:ServerScope;list:PluginList;updates:UpdateList;plan:Plan;detail:Detail};
type Action = 'enable'|'disable'|'remove';
const errorText=(error:unknown)=>error instanceof Error?error.message:String(error);
const matchesUpdate=(plugin:InstalledPlugin,update:PluginUpdate)=>
  plugin.managed&&plugin.enabled&&plugin.project_id===update.project_id&&
  plugin.filename===update.filename&&plugin.version_number===update.current_version;

// The selected server's read-only list and the plugin management target have
// separate owners. Each resource identity is also a request token. This uses
// the same external-store/visit pattern as STAB-03E, without sharing its state.
export class PluginDetails {
  private state:Snapshot={scope:{serverId:'',generation:0},list:{status:'idle'},updates:{status:'idle'},plan:{status:'idle'},detail:{scope:null,list:{status:'idle'}}};
  private listeners=new Set<()=>void>();
  private lifetime:object|null=null;
  private pending=new Set<string>();
  constructor(private readonly call:Call){}
  getSnapshot=()=>this.state;
  isActive=()=>this.lifetime!==null;
  subscribe=(listener:()=>void)=>{
    this.listeners.add(listener);
    return()=>{this.listeners.delete(listener);};
  };
  activate(){
    const lifetime={};
    this.lifetime=lifetime;
    if(this.state.detail.scope)this.publish({...this.state,detail:{scope:null,list:{status:'idle'}}});
    if(this.state.scope.serverId)this.beginTarget(this.state.scope.serverId);
    return()=>{if(this.lifetime===lifetime)this.lifetime=null;};
  }
  private publish(state:Snapshot){
    this.state=state;
    for(const listener of this.listeners)listener();
  }
  isCurrent(scope:ServerScope){
    return Boolean(this.lifetime&&scope.serverId&&this.state.scope===scope);
  }
  private ownsDetail(scope:ServerScope){
    return Boolean(this.lifetime&&scope.serverId&&this.state.detail.scope===scope);
  }
  selectTarget(serverId:string,force=false){
    if(!this.lifetime)return false;
    if(!force&&this.state.scope.serverId===serverId)return true;
    this.beginTarget(serverId);
    return true;
  }
  private beginTarget(serverId:string){
    const scope={serverId,generation:this.state.scope.generation+1};
    this.publish({...this.state,scope,list:{status:serverId?'loading':'idle'},updates:{status:'idle'},plan:{status:'idle'}});
    if(serverId)void this.loadTarget(scope);
  }
  setDetail(scope:ServerScope|null){
    if(!this.lifetime||this.state.detail.scope===scope)return;
    this.publish({...this.state,detail:{scope,list:{status:scope?'loading':'idle'}}});
    if(scope)void this.loadDetail(scope);
  }
  async refreshDetail(scope:ServerScope,list:PluginList){
    if(this.ownsDetail(scope)&&this.state.detail.list===list)await this.loadDetail(scope);
  }
  private async loadDetail(scope:ServerScope){
    if(!this.ownsDetail(scope))return;
    const request:PluginList={status:'loading'};
    this.publish({...this.state,detail:{scope,list:request}});
    try{
      const items=await this.call<InstalledPlugin[]>('list_installed_plugins',{serverId:scope.serverId});
      if(this.ownsDetail(scope)&&this.state.detail.list===request)this.publish({...this.state,detail:{scope,list:{status:'ready',value:items.map(item=>({...item}))}}});
    }catch(error){
      if(this.ownsDetail(scope)&&this.state.detail.list===request)this.publish({...this.state,detail:{scope,list:{status:'error',error:errorText(error)}}});
    }
  }
  async refreshTarget(scope:ServerScope,list:PluginList){
    if(this.isCurrent(scope)&&this.state.list===list)await this.loadTarget(scope);
  }
  private async loadTarget(scope:ServerScope){
    if(!this.isCurrent(scope))return;
    const request:PluginList={status:'loading'};
    this.publish({...this.state,list:request,updates:{status:'idle'},plan:{status:'idle'}});
    try{
      const items=await this.call<InstalledPlugin[]>('list_installed_plugins',{serverId:scope.serverId});
      if(this.isCurrent(scope)&&this.state.list===request)this.publish({...this.state,list:{status:'ready',value:items.map(item=>({...item}))}});
    }catch(error){
      if(this.isCurrent(scope)&&this.state.list===request)this.publish({...this.state,list:{status:'error',error:errorText(error)}});
    }
  }
  canUseList(scope:ServerScope,list:PluginList){
    return this.isCurrent(scope)&&this.state.list===list&&list.status==='ready'&&!this.pending.has(scope.serverId);
  }
  clearPlan(scope:ServerScope,expected?:Plan){
    if(this.isCurrent(scope)&&(!expected||this.state.plan===expected))this.publish({...this.state,plan:{status:'idle'}});
  }
  async checkUpdates(scope:ServerScope,list:PluginList){
    if(list.status!=='ready'||!this.canUseList(scope,list))return;
    const request:UpdateList={status:'loading'};
    this.publish({...this.state,updates:request,plan:{status:'idle'}});
    try{
      const items=await this.call<PluginUpdate[]>('check_plugin_updates',{serverId:scope.serverId});
      if(this.canUseList(scope,list)&&this.state.updates===request){
        const matching=items.filter(item=>list.value.some(plugin=>matchesUpdate(plugin,item)));
        this.publish({...this.state,updates:{status:'ready',value:matching.map(item=>({...item}))}});
      }
    }catch(error){
      if(this.canUseList(scope,list)&&this.state.updates===request)this.publish({...this.state,updates:{status:'error',error:errorText(error)}});
    }
  }
  async review(scope:ServerScope,list:PluginList,previous:Plan,versionId:string,projectId:string){
    if(!versionId||!projectId||!this.canUseList(scope,list)||this.state.plan!==previous)return false;
    const request:Plan={status:'loading'};
    this.publish({...this.state,plan:request});
    try{
      const plan=await this.call<PluginPlan>('resolve_plugin_install',{serverId:scope.serverId,versionId});
      if(!this.canUseList(scope,list)||this.state.plan!==request)return false;
      if(plan.server_id!==scope.serverId||plan.version_id!==versionId||plan.project_id!==projectId||!plan.fingerprint){
        throw new Error('Plugin plan does not match the requested server, project or version');
      }
      this.publish({...this.state,plan:{status:'ready',value:plan}});
      return true;
    }catch(error){
      if(this.canUseList(scope,list)&&this.state.plan===request)this.publish({...this.state,plan:{status:'error',error:errorText(error)}});
      return false;
    }
  }
  canReviewUpdate(scope:ServerScope,list:PluginList,updates:UpdateList,update:PluginUpdate){
    return this.canUseList(scope,list)&&list.status==='ready'&&this.state.updates===updates&&updates.status==='ready'&&
      updates.value.includes(update)&&list.value.some(plugin=>matchesUpdate(plugin,update));
  }
  async reviewUpdate(scope:ServerScope,list:PluginList,updates:UpdateList,previous:Plan,update:PluginUpdate){
    if(!this.canReviewUpdate(scope,list,updates,update))return false;
    return this.review(scope,list,previous,update.version_id,update.project_id);
  }
  canManage(scope:ServerScope,list:PluginList,filename:string,action:Action){
    return this.canUseList(scope,list)&&list.status==='ready'&&list.value.some(plugin=>plugin.filename===filename&&
      (action==='remove'||(action==='disable'&&plugin.enabled)||(action==='enable'&&!plugin.enabled)));
  }
  canCommit(scope:ServerScope,list:PluginList,plan:Plan){
    return this.canUseList(scope,list)&&this.state.plan===plan&&plan.status==='ready'&&
      plan.value.server_id===scope.serverId&&plan.value.operation!=='already_installed';
  }
  async manage(scope:ServerScope,list:PluginList,filename:string,action:Action){
    if(!this.canManage(scope,list,filename,action))return false;
    return this.mutate(scope.serverId,()=>this.call('manage_plugin',{serverId:scope.serverId,filename,action}));
  }
  async commit(scope:ServerScope,list:PluginList,plan:Plan){
    if(plan.status!=='ready'||!this.canCommit(scope,list,plan))return false;
    const pluginPlan=plan.value;
    return this.mutate(scope.serverId,()=>this.call('install_plugin',{
      serverId:scope.serverId,versionId:pluginPlan.version_id,confirmedFingerprint:pluginPlan.fingerprint,
    }));
  }
  private async mutate(serverId:string,action:()=>Promise<unknown>){
    this.pending.add(serverId);
    const detail=this.state.detail.scope?.serverId===serverId
      ?{scope:this.state.detail.scope,list:{status:'loading'} as PluginList}:this.state.detail;
    this.publish({...this.state,list:{status:'loading'},updates:{status:'idle'},plan:{status:'idle'},detail});
    try{
      await action();
      return true;
    }finally{
      try{
        // A target change never redirects a mutation. Refresh only read models
        // currently showing this server, including a later visit to the same ID.
        const scope=this.state.scope,detailScope=this.state.detail.scope;
        await Promise.all([
          scope.serverId===serverId?this.loadTarget(scope):undefined,
          detailScope?.serverId===serverId?this.loadDetail(detailScope):undefined,
        ]);
      }finally{
        this.pending.delete(serverId);
        // A ready snapshot may have been published while the mutation lock
        // was still held; notify so controls do not stay disabled.
        if(this.isCurrent(this.state.scope)&&this.state.scope.serverId===serverId)this.publish({...this.state});
      }
    }
  }
}
