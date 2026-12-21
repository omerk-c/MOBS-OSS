import type {Properties} from './types';

// One identity per visit, not merely per server ID: A -> B -> A is a new
// visit even if React batches the intermediate render.
export type ServerScope = Readonly<{serverId:string; generation:number}>;
export type Resource<T> =
  | {status:'idle'|'loading'}
  | {status:'error';error:string}
  | {status:'ready'|'writing';value:T};
type PropertyDraft = {values:Properties;initial:Properties};
type Snapshot = {scope:ServerScope;props:Resource<PropertyDraft>;mods:Resource<string[]>};
export type Call = <T>(name:string,args:Record<string,unknown>)=>Promise<T>;
type SaveResult = 'stale'|'unchanged'|'saved';

const changesFor = (draft:PropertyDraft):Properties =>
  Object.fromEntries(Object.entries(draft.values).filter(([key,val])=>val!==draft.initial[key]));
const errorText = (error:unknown) => error instanceof Error?error.message:String(error);

// Selection, reads and actions share one authoritative snapshot. React obtains
// immutable snapshots through useSyncExternalStore; handlers validate against
// the live owner before issuing IPC, even before the next render/effect.
export class ServerDetails {
  private state:Snapshot={scope:{serverId:'',generation:0},props:{status:'idle'},mods:{status:'idle'}};
  private listeners=new Set<()=>void>();
  private lifetime:object|null=null;
  private pendingProps=new Set<string>();
  private pendingMods=new Set<string>();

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
    if(this.state.scope.serverId)this.begin(this.state.scope.serverId);
    return()=>{if(this.lifetime===lifetime)this.lifetime=null;};
  }

  private publish(state:Snapshot){
    this.state=state;
    for(const listener of this.listeners)listener();
  }
  private owns(scope:ServerScope){
    return Boolean(this.lifetime && scope.serverId && this.state.scope===scope);
  }

  hasDirty(){
    const props=this.state.props;
    return (props.status==='ready'||props.status==='writing') && Object.keys(changesFor(props.value)).length>0;
  }
  select(serverId:string,confirmDiscard=()=>false){
    if(!this.lifetime)return false;
    const previous=this.state.scope;
    if(previous.serverId===serverId)return true;
    if(this.hasDirty()&&!confirmDiscard())return false;
    if(!this.lifetime||this.state.scope!==previous)return false;
    this.begin(serverId);
    return true;
  }
  private begin(serverId:string){
    const scope:ServerScope={serverId,generation:this.state.scope.generation+1};
    this.publish({scope,props:{status:serverId?'loading':'idle'},mods:{status:serverId?'loading':'idle'}});
    if(serverId){void this.loadProps(scope);void this.loadMods(scope);}
  }

  async retryProps(scope:ServerScope,failed:Resource<PropertyDraft>){
    if(this.owns(scope)&&failed.status==='error'&&this.state.props===failed)await this.loadProps(scope);
  }
  async retryMods(scope:ServerScope,failed:Resource<string[]>){
    if(this.owns(scope)&&failed.status==='error'&&this.state.mods===failed)await this.loadMods(scope);
  }

  async loadProps(scope:ServerScope){
    if(!this.owns(scope))return;
    const request:Resource<PropertyDraft>={status:'loading'};
    this.publish({...this.state,props:request});
    try{
      const {values}=await this.call<{values:Properties}>('read_properties',{id:scope.serverId});
      if(this.owns(scope)&&this.state.props===request){
        this.publish({...this.state,props:{status:'ready',value:{values:{...values},initial:{...values}}}});
      }
    }catch(error){
      if(this.owns(scope)&&this.state.props===request)this.publish({...this.state,props:{status:'error',error:errorText(error)}});
    }
  }
  async loadMods(scope:ServerScope){
    if(!this.owns(scope))return;
    const request:Resource<string[]>={status:'loading'};
    this.publish({...this.state,mods:request});
    try{
      const files=await this.call<string[]>('list_installed_mods',{serverId:scope.serverId});
      if(this.owns(scope)&&this.state.mods===request)this.publish({...this.state,mods:{status:'ready',value:[...files]}});
    }catch(error){
      if(this.owns(scope)&&this.state.mods===request)this.publish({...this.state,mods:{status:'error',error:errorText(error)}});
    }
  }
  // Install/modpack operations have their own target. Refresh only a currently
  // selected matching server, using a fresh request rather than an old closure.
  async refreshModsFor(serverId:string){
    const scope=this.state.scope;
    if(scope.serverId===serverId)await this.loadMods(scope);
  }

  edit(scope:ServerScope,key:string,value:string){
    const props=this.state.props;
    if(!this.owns(scope)||props.status!=='ready'||this.pendingProps.has(scope.serverId))return;
    this.publish({...this.state,props:{status:'ready',value:{...props.value,values:{...props.value.values,[key]:value}}}});
  }
  canSave(scope:ServerScope,props:Resource<PropertyDraft>){
    return this.owns(scope)&&this.state.props===props&&props.status==='ready'&&!this.pendingProps.has(scope.serverId);
  }
  async save(scope:ServerScope,props:Resource<PropertyDraft>):Promise<SaveResult>{
    if(props.status!=='ready'||!this.canSave(scope,props))return 'stale';
    const changes=changesFor(props.value);
    if(!Object.keys(changes).length)return 'unchanged';
    const id=scope.serverId;
    const writing:Resource<PropertyDraft>={status:'writing',value:props.value};
    this.pendingProps.add(id);
    this.publish({...this.state,props:writing});
    try{
      await this.call('write_properties',{id,changes,confirmOffline:false});
      if(this.owns(scope)&&this.state.props===writing){
        this.publish({...this.state,props:{status:'ready',value:{values:props.value.values,initial:{...props.value.values}}}});
      }else if(this.state.scope.serverId===id){
        // A later visit to A may have read before the write completed. Never
        // copy the old draft there; perform a fresh owned read instead.
        await this.loadProps(this.state.scope);
      }
      return 'saved';
    }catch(error){
      if(this.owns(scope)&&this.state.props===writing)this.publish({...this.state,props});
      else if(this.state.scope.serverId===id)await this.loadProps(this.state.scope);
      throw error;
    }finally{this.pendingProps.delete(id);}
  }

  canRemove(scope:ServerScope,mods:Resource<string[]>,filename:string){
    return this.owns(scope)&&this.state.mods===mods&&mods.status==='ready'&&mods.value.includes(filename)&&!this.pendingMods.has(scope.serverId);
  }
  async remove(scope:ServerScope,mods:Resource<string[]>,filename:string){
    if(!this.canRemove(scope,mods,filename))return false;
    const serverId=scope.serverId;
    this.pendingMods.add(serverId);
    this.publish({...this.state,mods:{status:'loading'}});
    try{
      await this.call('remove_mod',{serverId,filename});
      return true;
    }finally{
      try{await this.refreshModsFor(serverId);}
      finally{this.pendingMods.delete(serverId);}
    }
  }
}
