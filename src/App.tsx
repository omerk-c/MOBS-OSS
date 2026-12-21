import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore, type FormEvent, type ReactNode } from 'react';
import {
  Activity, Archive, DatabaseBackup, ArrowLeft, ArrowRight, Check, CircleHelp, Code2, Download,
  ExternalLink, FolderOpen, HardDrive, CloudUpload, Layers3, LayoutDashboard, LoaderCircle,
  PackagePlus, Play, Plus, RefreshCw, RotateCcw, Search, Send, Server as ServerIcon,
  Settings2, ShieldAlert, Square, Terminal, Trash2, WifiOff, X, RadioTower, Puzzle, Filter, Eraser, FileText, Folder, Save, ChevronUp, AlertTriangle, Users, ShieldCheck, UserRoundCog, UserX, Copy, Scissors, ClipboardPaste, Pencil, MoreHorizontal,
} from 'lucide-react';
import {open as fileDialog} from '@tauri-apps/plugin-dialog';
import {openUrl} from '@tauri-apps/plugin-opener';
import {call,errorText,subscribe} from './lib/api';
import {ServerDetails} from './lib/serverDetails';
import {PluginDetails} from './lib/pluginDetails';
import {explainError} from './lib/errors';
import {translate,type TranslationKey} from './lib/i18n';
import type {
  UpdateInstallProgress,UpdateInstallReadiness,UpdateRecoveryPoint,UpdateCheck,VelocityBackend,VelocityConfig,ServerSoftware,ServerLaunchArguments,PluginHit,PluginVersion,PluginUpdate,ConsoleLine,GameVersions,JavaRuntime,JavaCompatibility,ServerExitReport,LoaderVersion,ModHit,ModPlan,ModSearchResults,ModVersion,
  PackPreview,PackProject,PackSearchResults,PackVersionInfo,Page,RemovedServer, ArchivedServer,SearchFilters,Server,Settings,TaskProgress, BackupRecord, BackupPolicy, BackupStatus, MirrorPolicy, ExternalBackupPreview, ImportPreview, ImportServerInput, PlayitServerLink, PlayitAgentStatus, PlayitAgentLogTail, PlayitPublicStatus, PlayitAutoPolicy, PlayitAutoReport, ServerMetrics, ServerDirectoryListing, ServerFileSearchResults, ServerTextDocument, ServerFileSaveResult, ServerFileEntry, ServerFileOperationResult, PlayerOverview, PlayerAction,
} from './lib/types';

type Draft={name:string;root:string;game_version:string;loader:ServerSoftware;loader_version:string;java_path:string;memory_mb:number;eula_accepted:boolean};
type Notification={text:string;kind:'error'|'success'|'info'};
type RestartWait={id:string;name:string;token?:string;cancelRequested:boolean};
const MENU:{page:Page;key:TranslationKey;icon:typeof ServerIcon}[]=[
  {page:'dashboard',key:'dashboard',icon:LayoutDashboard},{page:'servers',key:'servers',icon:ServerIcon},
  {page:'create',key:'create',icon:Plus},{page:'mods',key:'mods',icon:Layers3},
  {page:'plugins',key:'plugins',icon:Puzzle},
  {page:'modpacks',key:'modpacks',icon:Archive},{page:'downloads',key:'downloads',icon:Download},
  {page:'backups',key:'backupNav',icon:DatabaseBackup},
  {page:'playit',key:'playitNav',icon:RadioTower},
  {page:'settings',key:'settings',icon:Settings2},{page:'about',key:'about',icon:CircleHelp},
];
const PROPS:{key:string;label:TranslationKey;type:'text'|'number'|'select'|'boolean';options?:string[]}[]=[
  {key:'server-port',label:'serverPort',type:'number'}, {key:'max-players',label:'maxPlayers',type:'number'},
  {key:'motd',label:'motd',type:'text'}, {key:'difficulty',label:'difficulty',type:'select',options:['peaceful','easy','normal','hard']},
  {key:'gamemode',label:'gamemode',type:'select',options:['survival','creative','adventure','spectator']},
  {key:'view-distance',label:'viewDistance',type:'number'}, {key:'simulation-distance',label:'simulationDistance',type:'number'},
  {key:'pvp',label:'pvp',type:'boolean'}, {key:'white-list',label:'whitelist',type:'boolean'},
  {key:'online-mode',label:'onlineAuth',type:'boolean'},
];
const PACK_CATEGORIES=['adventure','challenging','combat','kitchen-sink','lightweight','magic','multiplayer','optimization','quests','technology','vanilla+','worldgen'];
const CATEGORIES=['cursed','adventure','decoration','economy','equipment','food','game-mechanics','library','magic','management','mobs','optimization','social','storage','technology','transportation','utility','worldgen'];
const isModdedServer=(server:Server)=>['fabric','forge','neoforge','quilt'].includes(server.loader);
const isPluginServer=(server:Server)=>['paper','spigot','purpur'].includes(server.loader);
const PLUGIN_CATEGORIES=['economy','game-mechanics','library','management','minigame','optimization','social','storage','technology','utility','worldgen','adventure','decoration','equipment','mobs'];
const compatiblePlugin=(version:PluginVersion,server:Server)=>version.game_versions.includes(server.game_version)&&version.loaders.some(loader=>((server.loader==='paper'?['paper','spigot','bukkit']:server.loader==='spigot'?['spigot','bukkit']:server.loader==='purpur'?['purpur','paper','spigot','bukkit']:[]) as string[]).includes(loader));
const initialFilter:SearchFilters={query:'',game_version:null,loader:null,category:null,environment:null,sort:'downloads',offset:0};
const fmtNum=(n:number)=>new Intl.NumberFormat('en',{notation:'compact',maximumFractionDigits:1}).format(n);
const formatBytes=(n:number)=>n>1_000_000?`${(n/1_000_000).toFixed(1)} MB`:`${Math.round(n/1000)} KB`;
type ConsoleFilter = 'all'|'issues'|'stdout'|'stderr';
type PerformancePoint = {timestamp:number;cpu:number|null;memoryMiB:number};
const formatUptime=(seconds:number)=>{
  const whole=Math.max(0,Math.floor(seconds));
  const hours=Math.floor(whole/3600);
  return `${Math.floor(hours/24)>0?`${Math.floor(hours/24)}d `:''}${String(hours%24).padStart(2,'0')}:${String(Math.floor((whole%3600)/60)).padStart(2,'0')}:${String(whole%60).padStart(2,'0')}`;
};
function MetricTrend({title,points,kind,color}:{title:string;points:PerformancePoint[];kind:'cpu'|'memoryMiB';color:string}){
  const values=points.map(p=>p[kind]);
  const valid=values.filter((v):v is number=>v!==null&&Number.isFinite(v));
  const scale=Math.max(kind==='cpu'?100:256,Math.ceil(Math.max(...valid,0)*1.15));
  const coords=values.map((v,i)=>v===null?null:{x:10+(i/Math.max(1,values.length-1))*540,y:104-(Math.min(v,scale)/scale)*92});
  const segments:{x:number;y:number}[][]=[];
  for(const point of coords){if(point){if(!segments.length||!segments[segments.length-1].length)segments.push([]);segments[segments.length-1].push(point);}else if(segments.length)segments.push([]);}
  return <div className="rounded-lg border border-[#393e44] bg-[#191c20] p-4 min-w-0">
    <div className="flex justify-between items-center gap-2 mb-2"><span className="text-[13px] font-semibold">{title}</span>
      <span className="text-[11px] text-[#87909c]">{valid.length} samples · {scale}{kind==='cpu'?'%':' MiB'}</span></div>
    <svg role="img" aria-label={title} viewBox="0 0 560 120" className="w-full h-[126px]" preserveAspectRatio="none">
      {[12,58,104].map(y=><line key={y} x1="10" y1={y} x2="550" y2={y} stroke="#30353b" strokeDasharray="4 5" strokeWidth="1"/>)}
      {segments.filter(g=>g.length>1).map((g,i)=><polyline key={i} fill="none" stroke={color} strokeWidth="2.5" strokeLinejoin="round" strokeLinecap="round" points={g.map(p=>`${p.x},${p.y}`).join(' ')}/>)}
      {coords.length>0&&coords[coords.length-1]&&<circle cx={coords[coords.length-1]!.x} cy={coords[coords.length-1]!.y} r="3.5" fill={color}/>}
    </svg>
  </div>;
}

function ServerFileManager({serverId,running,disabled,t,onDirtyChange}:{serverId:string;running:boolean;disabled:boolean;t:(key:TranslationKey)=>string;onDirtyChange:(dirty:boolean)=>void}){
  const [folder,setFolder]=useState('');
  const [listing,setListing]=useState<ServerDirectoryListing|null>(null);
  const [document,setDocument]=useState<ServerTextDocument|null>(null);
  const [draftText,setDraftText]=useState('');
  const [loading,setLoading]=useState(false);
  const [error,setError]=useState('');
  const [savedBackup,setSavedBackup]=useState('');
  const [selection,setSelection]=useState<ServerFileEntry|null>(null);
  const [clipboard,setClipboard]=useState<{path:string;mode:'copy'|'move'}|null>(null);
  const [fileNotice,setFileNotice]=useState('');
  const [filenameQuery,setFilenameQuery]=useState('');
  const [nameResults,setNameResults]=useState<ServerFileSearchResults|null>(null);
  const [searchingNames,setSearchingNames]=useState(false);
  const [findOpen,setFindOpen]=useState(false);
  const [findQuery,setFindQuery]=useState('');
  const [matchIndex,setMatchIndex]=useState(-1);
  const findInput=useRef<HTMLInputElement>(null);
  const editor=useRef<HTMLTextAreaElement>(null);
  const dirty=Boolean(document&&draftText!==document.content);
  const matches=useMemo(()=>{
    if(!findQuery||findQuery.length>200)return [];
    const escaped=findQuery.replace(/[.*+?^${}()|[\]\\]/g,'\\$&');
    const matcher=new RegExp(escaped,'gi');
    const positions:number[]=[];let match:RegExpExecArray|null;
    while((match=matcher.exec(draftText))!==null && positions.length<10000){positions.push(match.index);}
    return positions;
  },[draftText,findQuery]);
  const navigateMatch=(direction:1|-1)=>{
    if(!matches.length)return;
    const next=matchIndex<0?(direction===1?0:matches.length-1):(matchIndex+direction+matches.length)%matches.length;
    setMatchIndex(next);
    const keepSearchFocus=window.document.activeElement===findInput.current;
    editor.current?.focus();
    editor.current?.setSelectionRange(matches[next],matches[next]+findQuery.length);
    if(keepSearchFocus)findInput.current?.focus();
  };
  useEffect(()=>{setMatchIndex(-1);},[findQuery,document?.relative_path]);
  useEffect(()=>{
    const onKeyboard=(event:KeyboardEvent)=>{
      if(document&&(event.ctrlKey||event.metaKey)&&event.key.toLowerCase()==='f'){
        event.preventDefault();setFindOpen(true);
        window.setTimeout(()=>findInput.current?.focus(),0);
      }else if(findOpen&&event.key==='Escape'){event.preventDefault();setFindOpen(false);}
    };
    window.addEventListener('keydown',onKeyboard);
    return()=>window.removeEventListener('keydown',onKeyboard);
  },[document,findOpen]);
  useEffect(()=>{
    const search=filenameQuery.trim();
    if(search.length<2){setNameResults(null);setSearchingNames(false);return;}
    setNameResults(null);setSearchingNames(true);
    let cancelled=false;
    const timer=window.setTimeout(()=>{
      call<ServerFileSearchResults>('search_server_files',{serverId,query:search})
        .then(result=>{if(!cancelled){setNameResults(result);setError('');}})
        .catch(err=>{if(!cancelled){setNameResults(null);setError(errorText(err));}})
        .finally(()=>{if(!cancelled)setSearchingNames(false);});
    },280);
    return()=>{cancelled=true;window.clearTimeout(timer);};
  },[filenameQuery,serverId]);
  useEffect(()=>{onDirtyChange(dirty);return()=>onDirtyChange(false);},[dirty,onDirtyChange]);
  const allowLeaving=()=>!dirty||window.confirm(t('filesChanged'));
  const loadFolder=async(target:string)=>{
    setLoading(true);setError('');
    try{
      const result=await call<ServerDirectoryListing>('list_server_files',{serverId,relativePath:target});
      setFolder(target);setListing(result);setDocument(null);setDraftText('');setSavedBackup('');
      setFilenameQuery('');setNameResults(null);setFindOpen(false);setSelection(null);
    }catch(err){setError(errorText(err));}finally{setLoading(false);}
  };
  const openFile=async(path:string)=>{
    if(!allowLeaving())return;
    setLoading(true);setError('');
    try{
      const result=await call<ServerTextDocument>('read_server_file',{serverId,relativePath:path});
      const targetFolder=path.split('/').slice(0,-1).join('/');
      if(targetFolder!==folder){
        const destination=await call<ServerDirectoryListing>('list_server_files',{serverId,relativePath:targetFolder});
        setFolder(targetFolder);setListing(destination);
      }
      setFilenameQuery('');setNameResults(null);
      setDocument(result);setDraftText(result.content);setSavedBackup('');setSelection(null);setFindOpen(false);setFindQuery('');
    }catch(err){setError(errorText(err));}finally{setLoading(false);}
  };
  const save=async()=>{
    if(!document||!dirty||running||!document.editable||disabled)return;
    setLoading(true);setError('');
    try{
      const result=await call<ServerFileSaveResult>('save_server_file',{
        serverId,relativePath:document.relative_path,content:draftText,expectedSha256:document.sha256,
      });
      setDocument({...document,content:draftText,sha256:result.sha256,size_bytes:result.size_bytes});
      setSavedBackup(result.backup_path);
    }catch(err){setError(errorText(err));}finally{setLoading(false);}
  };
  const performFileOperation=async(command:'rename_server_entry'|'copy_server_entry'|'move_server_entry'|'trash_server_entry',args:Record<string,string>)=>{
    if(running||disabled||loading||!allowLeaving())return;
    setLoading(true);setError('');setFileNotice('');
    try{
      const outcome=await call<ServerFileOperationResult>(command,{serverId,...args});
      const refreshed=await call<ServerDirectoryListing>('list_server_files',{serverId,relativePath:folder});
      setListing(refreshed);setDocument(null);setDraftText('');setSavedBackup('');
      setSelection(null);setFilenameQuery('');setNameResults(null);setFindOpen(false);
      if(command==='move_server_entry')setClipboard(null);
      setFileNotice(command==='trash_server_entry'?`${t('filesTrashed')} ${outcome.trash_path??''}`:t('filesOperationDone'));
    }catch(err){setError(errorText(err));}finally{setLoading(false);}
  };
  const renameSelected=()=>{
    if(!selection||running||disabled||loading)return;
    const newName=window.prompt(t('filesRenamePrompt'),selection.name);
    if(newName===null||!newName.trim())return;
    void performFileOperation('rename_server_entry',{relativePath:selection.relative_path,newName:newName.trim()});
  };
  const trashSelected=()=>{
    if(!selection||running||disabled||loading)return;
    if(window.confirm(`${t('filesTrashConfirm')}\n${selection.relative_path}`)){
      void performFileOperation('trash_server_entry',{relativePath:selection.relative_path});
    }
  };
  const pasteFile=()=>{
    if(!clipboard||running||disabled||loading)return;
    void performFileOperation(clipboard.mode==='copy'?'copy_server_entry':'move_server_entry',
      {relativePath:clipboard.path,destinationDir:folder});
  };
  useEffect(()=>{
    let active=true;
    call<ServerDirectoryListing>('list_server_files',{serverId,relativePath:''})
      .then(result=>{if(active){setListing(result);setError('');}})
      .catch(err=>{if(active)setError(errorText(err));});
    return()=>{active=false;};
  },[serverId]);
  const parent=folder.split('/').slice(0,-1).join('/');
  return <div className="p-5 space-y-4">
    <div className="flex items-start justify-between gap-3 flex-wrap">
      <div><h3 className="text-[16px] font-semibold">{t('filesTitle')}</h3><p className="muted text-[12px] mt-1">{t('filesLead')}</p></div>
      <button type="button" className="btn" disabled={loading||disabled} onClick={()=>{if(allowLeaving())void loadFolder(folder);}}><RefreshCw size={14}/>{t('filesRefresh')}</button>
    </div>
    {error&&<div role="alert" className="rounded-lg border border-[#815350] bg-[#291d1d] px-3 py-2 text-[12px] text-[#f3bbb4] break-words">{error}</div>}
    {fileNotice&&<div role="status" className="rounded-lg border border-[#445e4b] bg-[#1b2820] px-3 py-2 text-[12px] text-[#b5d8bc] break-all">{fileNotice}</div>}
    {running&&<div className="rounded-lg border border-[#66533c] bg-[#2b241c] px-3 py-2 text-[12px] text-[#e7ccaa] flex gap-2 items-center"><AlertTriangle size={16}/>{t('filesRunning')}</div>}
    <div className="flex flex-wrap items-center gap-2 text-[12px]">
      <button type="button" className="btn btn-quiet" disabled={loading||!folder} onClick={()=>{if(allowLeaving())void loadFolder(parent);}}><ChevronUp size={15}/>{t('filesUp')}</button>
      <span className="font-mono break-all text-[#b8c0c9]">{t('filesRoot')}{folder?` / ${folder}`:''}</span>
    </div>
    <div className="rounded-lg border border-[#393e44] bg-[#1c2126] px-3 py-3 space-y-2">
      <div className="flex items-center justify-between flex-wrap gap-2">
        <span className="text-[12px] font-medium break-all">{selection?`${t('filesSelected')}: ${selection.relative_path}`:t('filesSelectHint')}</span>
        {selection&&<button type="button" className="btn btn-quiet !p-1" onClick={()=>setSelection(null)} aria-label={t('filesClearSelection')}><X size={15}/></button>}
      </div>
      <div className="flex flex-wrap gap-2">
        <button type="button" className="btn btn-quiet" disabled={!selection||loading||disabled||running} onClick={renameSelected}><Pencil size={14}/>{t('filesRename')}</button>
        <button type="button" className="btn btn-quiet" disabled={!selection||loading||disabled} onClick={()=>{if(selection){setClipboard({path:selection.relative_path,mode:'copy'});setFileNotice(t('filesCopied'));}}}><Copy size={14}/>{t('filesCopy')}</button>
        <button type="button" className="btn btn-quiet" disabled={!selection||loading||disabled} onClick={()=>{if(selection){setClipboard({path:selection.relative_path,mode:'move'});setFileNotice(t('filesCutReady'));}}}><Scissors size={14}/>{t('filesCut')}</button>
        <button type="button" className="btn btn-quiet" disabled={!clipboard||loading||disabled||running} onClick={pasteFile}><ClipboardPaste size={14}/>{t('filesPaste')}</button>
        <button type="button" className="btn btn-quiet text-[#e7a49d]" disabled={!selection||loading||disabled||running} onClick={trashSelected}><Trash2 size={14}/>{t('filesDelete')}</button>
      </div>
      {clipboard&&<div className="text-[11px] text-[#b8c0c9] break-all">{clipboard.mode==='copy'?t('filesCopyReady'):t('filesMoveReady')}: {clipboard.path} → {t('filesRoot')}{folder?` / ${folder}`:''}</div>}
      <p className="text-[11px] muted">{t('filesActionsHint')}</p>
    </div>
    <div className="grid grid-cols-1 xl:grid-cols-[minmax(220px,42%)_minmax(0,1fr)] gap-4">
      <div className="rounded-lg border border-[#393e44] bg-[#1a1e22] min-w-0 overflow-hidden">
        <div className="flex items-center gap-2 border-b border-line px-3 py-3">
          <Search size={15} className="muted shrink-0"/>
          <input className="field flex-1 min-w-0 !text-[12px]" value={filenameQuery} maxLength={120}
            aria-label={t('filesSearchName')} placeholder={t('filesSearchName')} onChange={e=>setFilenameQuery(e.target.value)}/>
          {filenameQuery&&<button type="button" className="btn btn-quiet !p-1" onClick={()=>setFilenameQuery('')} aria-label={t('filesClearSearch')}><X size={15}/></button>}
        </div>
        <div className="flex justify-between px-4 py-3 text-[11px] muted border-b border-line"><span>{filenameQuery.trim().length>=2?t('filesSearchScope'):t('filesName')}</span><span>{t('filesSize')}</span></div>
        <div className="max-h-[430px] overflow-y-auto">
          {filenameQuery.trim().length===1?<p className="p-4 text-[12px] muted">{t('filesSearchMin')}</p>:
          filenameQuery.trim().length>=2&&searchingNames?<p className="p-4 text-[12px] muted">{t('filesSearching')}</p>:
          filenameQuery.trim().length>=2&&!nameResults?<p className="p-4 text-[12px] muted">{t('filesEmpty')}</p>:
          filenameQuery.trim().length>=2&&nameResults?.entries.length===0?<p className="p-4 text-[12px] muted">{t('filesNoMatches')}</p>:
          !listing?<p className="p-4 text-[12px] muted">{loading?'…':t('filesEmpty')}</p>:
          filenameQuery.trim().length<2&&listing.entries.length===0?<p className="p-4 text-[12px] muted">{t('filesEmpty')}</p>:
            (filenameQuery.trim().length>=2?nameResults!.entries:listing.entries).map(entry=><div key={entry.relative_path} className={`flex items-center border-b border-[#30353b] ${selection?.relative_path===entry.relative_path?'bg-[#35404b]':'hover:bg-[#262c32]'}`}>
              <button type="button" disabled={loading||entry.is_symlink}
                title={entry.is_symlink?t('filesLink'):!entry.is_dir&&!entry.editable?t('filesUnsupported'):entry.relative_path}
                className="min-w-0 flex-1 flex items-center gap-2 px-3 py-2.5 text-left text-[12px] disabled:opacity-45 disabled:cursor-not-allowed"
                onClick={()=>{if(entry.is_dir){if(allowLeaving())void loadFolder(entry.relative_path);}else if(entry.editable)void openFile(entry.relative_path);else setSelection(entry);}}>
                {entry.is_dir?<Folder size={16} className="text-[#e7c788] shrink-0"/>:<FileText size={16} className="text-[#b2c6dd] shrink-0"/>}
                <span className="min-w-0 flex-1 truncate" title={entry.relative_path}>{filenameQuery.trim().length>=2?entry.relative_path:entry.name}</span>
                <span className="text-[#8c949e] shrink-0">{entry.size_bytes===null?'':formatBytes(entry.size_bytes)}</span>
              </button>
              <button type="button" className="btn btn-quiet !p-2 !mr-1" disabled={loading||entry.is_symlink}
                onClick={()=>setSelection(entry)} title={t('filesSelect')} aria-label={`${t('filesSelect')}: ${entry.relative_path}`}>
                <MoreHorizontal size={17}/>
              </button>
            </div>)}
        </div>
        {filenameQuery.trim().length>=2&&nameResults?.truncated&&<p className="p-3 text-[11px] text-[#e7ccaa]">{t('filesSearchLimit')}</p>}
        {filenameQuery.trim().length<2&&listing?.truncated&&<p className="p-3 text-[11px] text-[#e7ccaa]">{t('filesTooMany')}</p>}
      </div>
      <div className="min-w-0 rounded-lg border border-[#393e44] bg-[#1a1e22] p-3">
        {!document?<p className="text-[12px] muted px-2 py-3">{t('filesNoFile')}</p>:<div className="flex flex-col gap-3">
          <div className="text-[12px] font-mono break-all font-semibold">{document.relative_path}</div>
          {!document.editable&&<p className="text-[12px] muted">{t('filesReadOnly')}</p>}
          <div className="flex items-center justify-between gap-2 flex-wrap">
            <span className="muted text-[11px]">{t('filesFindHint')}</span>
            <button type="button" className="btn btn-quiet" onClick={()=>{setFindOpen(true);window.setTimeout(()=>findInput.current?.focus(),0);}}><Search size={14}/>{t('filesFind')}</button>
          </div>
          {findOpen&&<div className="rounded-lg border border-[#414a53] bg-[#22282e] p-2 flex items-center gap-2 flex-wrap">
            <input ref={findInput} className="field flex-1 min-w-[140px] !text-[12px]" value={findQuery} maxLength={200}
              placeholder={t('filesFindPlaceholder')} aria-label={t('filesFind')}
              onChange={e=>setFindQuery(e.target.value)} onKeyDown={e=>{if(e.key==='Enter'){e.preventDefault();navigateMatch(e.shiftKey?-1:1);}}}/>
            <span className="muted text-[11px]" aria-live="polite">{!findQuery?'—':`${matches.length?matchIndex+1:0} / ${matches.length}${matches.length===10000?'+':''}`}</span>
            <button type="button" className="btn btn-quiet !p-2" disabled={!matches.length} aria-label={t('filesFindPrev')} onClick={()=>navigateMatch(-1)}><ChevronUp size={15}/></button>
            <button type="button" className="btn btn-quiet !p-2" disabled={!matches.length} aria-label={t('filesFindNext')} onClick={()=>navigateMatch(1)}><ArrowRight size={15}/></button>
            <button type="button" className="btn btn-quiet !p-2" aria-label={t('filesFindClose')} onClick={()=>setFindOpen(false)}><X size={15}/></button>
          </div>}
          <textarea ref={editor} aria-label={document.relative_path} spellCheck={false} className="field !font-mono !text-[12px] w-full min-h-[290px] resize-y" value={draftText}
            readOnly={!document.editable||running} onChange={e=>setDraftText(e.target.value)} />
          <div className="flex justify-between items-center gap-2 flex-wrap">
            <span className="text-[11px] muted">{formatBytes(new TextEncoder().encode(draftText).length)} {dirty?'• *':''}</span>
            <div className="flex gap-2">
              <button type="button" className="btn btn-quiet" disabled={loading} onClick={()=>{if(allowLeaving())void openFile(document.relative_path);}}><RefreshCw size={14}/>{t('filesReload')}</button>
              <button type="button" className="btn btn-primary" disabled={loading||disabled||running||!dirty||!document.editable||new TextEncoder().encode(draftText).length>1048576} onClick={()=>void save()}><Save size={14}/>{t('filesSave')}</button>
            </div>
          </div>
          {savedBackup&&<div className="rounded-lg border border-[#445e4b] px-3 py-2 text-[11px] text-[#b5d8bc] break-all">{t('filesSaved')}<div className="mt-1">{t('filesBackup')}: {savedBackup}</div></div>}
        </div>}
      </div>
    </div>
  </div>;
}


/** All changes are sent to Minecraft's command parser, never written into live JSON files. */
function ServerPlayerManager({serverId,running,disabled,t}:{serverId:string;running:boolean;disabled:boolean;t:(key:TranslationKey)=>string}){
  const [overview,setOverview]=useState<PlayerOverview|null>(null);
  const [name,setName]=useState('');
  const [sending,setSending]=useState(false);
  const [error,setError]=useState('');
  const [success,setSuccess]=useState('');
  const validName=/^[A-Za-z0-9_]{3,16}$/.test(name.trim());
  const load=useCallback(async()=>{
    try{setOverview(await call<PlayerOverview>('get_player_overview',{serverId}));setError('');}
    catch(err){setError(errorText(err));}
  },[serverId]);
  useEffect(()=>{
    let active=true;
    const poll=async()=>{
      try{const result=await call<PlayerOverview>('get_player_overview',{serverId});if(active){setOverview(result);setError('');}}
      catch(err){if(active)setError(errorText(err));}
    };
    void poll();
    const timer=window.setInterval(()=>void poll(),3000);
    return()=>{active=false;window.clearInterval(timer);};
  },[serverId]);
  useEffect(()=>{
    if(!running)return;
    const refresh=()=>call('request_player_list',{serverId}).catch(err=>setError(errorText(err)));
    void refresh();
    const timer=window.setInterval(()=>void refresh(),10000);
    return()=>window.clearInterval(timer);
  },[serverId,running]);
  const act=async(action:PlayerAction)=>{
    if(sending||disabled||!running)return;
    const needsName=!['whitelist_enable','whitelist_disable'].includes(action);
    if(needsName&&!validName)return;
    const confirmKey:Partial<Record<PlayerAction,TranslationKey>>={
      op_grant:'playersOpConfirm',kick:'playersKickConfirm',whitelist_disable:'playersWhitelistOffConfirm',
    };
    if(confirmKey[action]&&!window.confirm(t(confirmKey[action]!)))return;
    setSending(true);setError('');setSuccess('');
    try{
      await call('manage_player',{serverId,action,playerName:needsName?name.trim():null,confirmed:true});
      setSuccess(t('playersCommandSent'));
      // Data can be briefly stale while Minecraft applies and persists the command.
      await load();
    }catch(err){setError(errorText(err));}finally{setSending(false);}
  };
  const blocked=disabled||sending||!running;
  const badge=(value:boolean|null|undefined)=>value===null||value===undefined?t('playersWhitelistUnknown'):value?t('on'):t('off');
  const renderNames=(items:{name:string}[],key:string)=>items.length?items.map(item=><button type="button" key={`${key}-${item.name}`}
    className="px-3 py-1.5 border border-line rounded-md text-[12px] hover:bg-[#343940] break-all"
    onClick={()=>setName(item.name)} title={t('playersSelectHint')}>{item.name}</button>):<span className="muted text-[12px]">{t('playersEmpty')}</span>;
  return <div className="p-5 space-y-5">
    <div className="flex flex-wrap items-start justify-between gap-3">
      <div><h3 className="text-[16px] font-semibold">{t('playersTitle')}</h3><p className="muted text-[12px] mt-1">{t('playersLead')}</p></div>
      <button type="button" className="btn" disabled={sending||disabled}
        onClick={()=>{void load();if(running)void call('request_player_list',{serverId}).catch(err=>setError(errorText(err)));}}>
        <RefreshCw size={14}/>{t('playersRefresh')}
      </button>
    </div>
    {error&&<div role="alert" className="rounded-lg border border-[#815350] bg-[#291d1d] px-3 py-2 text-[12px] text-[#f3bbb4]">{error}</div>}
    {success&&<div role="status" className="rounded-lg border border-[#425e4b] bg-[#1b2920] px-3 py-2 text-[12px] text-[#a8d2b2]">{success}</div>}
    {!running&&<div className="rounded-md border border-[#66533c] px-3 py-2 text-[12px] text-[#e7ccaa]">{t('playersOffline')}</div>}
    <div className="grid grid-cols-1 xl:grid-cols-3 gap-3">
      <div className="border border-line rounded-lg p-4 min-w-0">
        <div className="flex gap-2 items-center mb-3"><Users size={17}/><h4 className="text-[13px] font-semibold">{t('playersOnline')} {running&&overview?.online?`(${overview.online.online_count}/${overview.online.max_players})`:''}</h4></div>
        <div className="flex gap-2 flex-wrap">{running&&overview?.online?renderNames(overview.online.online_players.map(name=>({name})),'online'):<span className="muted text-[12px]">{t('playersListUnknown')}</span>}</div>
      </div>
      <div className="border border-line rounded-lg p-4 min-w-0">
        <div className="flex gap-2 items-center mb-3"><ShieldCheck size={17}/><h4 className="text-[13px] font-semibold">{t('playersWhitelist')} ({overview?.whitelisted.length??0})</h4></div>
        <div className="flex gap-2 flex-wrap">{overview?renderNames(overview.whitelisted,'allowed'):<span className="muted text-[12px]">—</span>}</div>
      </div>
      <div className="border border-line rounded-lg p-4 min-w-0">
        <div className="flex gap-2 items-center mb-3"><UserRoundCog size={17}/><h4 className="text-[13px] font-semibold">{t('playersOperators')} ({overview?.operators.length??0})</h4></div>
        <div className="flex gap-2 flex-wrap">{overview?renderNames(overview.operators,'ops'):<span className="muted text-[12px]">—</span>}</div>
      </div>
    </div>
    <div className="rounded-lg border border-line p-4 space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <h4 className="text-[13px] font-semibold">{t('playersActions')}</h4>
        <span className="muted text-[12px]">{t('playersWhitelistStatus')}: {badge(overview?.whitelist_enabled)}</span>
      </div>
      <label className="label" htmlFor="mobs-player-name">{t('playersChoose')}</label>
      <input id="mobs-player-name" className="field w-full max-w-md" maxLength={16} autoComplete="off" value={name}
        placeholder="Steve" onChange={e=>setName(e.target.value)}/>
      <p className="muted text-[11px]">{t('playersNameHelp')}</p>
      <div className="flex gap-2 flex-wrap">
        <button className="btn" disabled={blocked||!validName} onClick={()=>void act('whitelist_add')}><Plus size={14}/>{t('playersAllow')}</button>
        <button className="btn" disabled={blocked||!validName} onClick={()=>void act('whitelist_remove')}><X size={14}/>{t('playersDeny')}</button>
        <button className="btn" disabled={blocked||!validName} onClick={()=>void act('op_grant')}><ShieldCheck size={14}/>{t('playersOp')}</button>
        <button className="btn" disabled={blocked||!validName} onClick={()=>void act('op_revoke')}><UserRoundCog size={14}/>{t('playersDeop')}</button>
        <button className="btn" disabled={blocked||!validName} onClick={()=>void act('kick')}><UserX size={14}/>{t('playersKick')}</button>
      </div>
      <div className="flex flex-wrap gap-2 border-t border-line pt-3">
        <button className="btn" disabled={blocked} onClick={()=>void act('whitelist_enable')}>{t('playersWhitelistOn')}</button>
        <button className="btn" disabled={blocked} onClick={()=>void act('whitelist_disable')}><ShieldAlert size={14}/>{t('playersWhitelistOff')}</button>
      </div>
    </div>
    <p className="muted text-[11px]">{t('playersListNote')}</p>
  </div>;
}

function mergeConsoleLines(existing:ConsoleLine[],incoming:ConsoleLine[]):ConsoleLine[]{
  const unique=new Map<number,ConsoleLine>();
  for(const line of existing)unique.set(line.sequence,line);
  for(const line of incoming)unique.set(line.sequence,line);
  return [...unique.values()].sort((a,b)=>a.sequence-b.sequence).slice(-2000);
}


function ShellTitle({title,description,right}:{title:string;description:string;right?:ReactNode}){
  return <div className="flex flex-wrap justify-between gap-4 items-start mb-7">
    <div><div className="eyebrow mb-2">MINECRAFT OPEN BUILD SYSTEM</div>
      <h1 className="text-[27px] leading-tight font-semibold tracking-[-.04em] text-white">{title}</h1>
      <p className="muted mt-2 max-w-[760px]">{description}</p></div>{right}
  </div>;
}
function Empty({icon:Icon,title,text,action}:{icon:typeof ServerIcon;title:string;text:string;action?:ReactNode}){
  return <div className="panel flex flex-col items-center text-center justify-center min-h-[230px] px-8 py-10">
    <Icon className="text-[#686f78] mb-4" size={29}/><h3 className="text-base font-semibold">{title}</h3>
    <p className="muted max-w-[530px] mt-2 mb-5">{text}</p>{action}
  </div>;
}
function Modal({title,onClose,children}:{title:string;onClose:()=>void;children:ReactNode}){
  return <div className="fixed inset-0 z-50 bg-black/75 flex items-center justify-center p-5" onMouseDown={e=>{if(e.target===e.currentTarget)onClose();}}>
    <section role="dialog" aria-modal="true" aria-label={title} className="panel w-full max-w-[680px] max-h-[88vh] overflow-y-auto shadow-2xl">
      <div className="flex items-center justify-between border-b border-line px-6 py-4 sticky top-0 bg-[#22252a] z-10"><h2 className="font-semibold text-lg">{title}</h2>
      <button className="btn btn-quiet !p-2" aria-label="Close" onClick={onClose}><X size={18}/></button></div>
      <div className="p-6">{children}</div>
    </section>
  </div>;
}

function App(){
  const [page,setPage]=useState<Page>('dashboard');
  const [updateCheck,setUpdateCheck]=useState<UpdateCheck|null>(null);
  const [updateChecking,setUpdateChecking]=useState(false);
  const [updateHidden,setUpdateHidden]=useState(false);
  const [installDialog,setInstallDialog]=useState(false);
  const [installApproved,setInstallApproved]=useState(false);
  const [installBusy,setInstallBusy]=useState(false);
  const [installProgress,setInstallProgress]=useState<UpdateInstallProgress|null>(null);
  const [installReadiness,setInstallReadiness]=useState<UpdateInstallReadiness|null>(null);
  const [installError,setInstallError]=useState('');
  const [recoveryPoints,setRecoveryPoints]=useState<UpdateRecoveryPoint[]>([]);
  const [recoveryBusy,setRecoveryBusy]=useState(false);
  const [recoveryError,setRecoveryError]=useState('');
  const [settings,setSettings]=useState<Settings|null>(null);
  const settingsRef=useRef<Settings|null>(null);
  settingsRef.current=settings;
  const language=settings?.language==='tr'?'tr':'en';
  const languageRef=useRef<'tr'|'en'>('en');
  languageRef.current=language;
  const t=(key:TranslationKey)=>translate(language,key);
  const [servers,setServers]=useState<Server[]>([]);
  const serversRef=useRef<Server[]>([]);
  serversRef.current=servers;
  const [archives,setArchives]=useState<ArchivedServer[]>([]);
  const [details]=useState(()=>new ServerDetails(call));
  const detailsView=useSyncExternalStore(details.subscribe,details.getSnapshot);
  const selectedId=detailsView.scope.serverId;
  useLayoutEffect(()=>details.activate(),[details]);
  const [versions,setVersions]=useState<GameVersions|null>(null);
  const [javaList,setJavaList]=useState<JavaRuntime[]>([]);
  const [javaCheck,setJavaCheck]=useState<JavaCompatibility|null>(null);
  const [javaCheckLoading,setJavaCheckLoading]=useState(false);
  const [javaCheckError,setJavaCheckError]=useState('');
  const [javaCheckNonce,setJavaCheckNonce]=useState(0);
  const [javaPathEdit,setJavaPathEdit]=useState('');
  const [serverAutostartPolicy,setServerAutostartPolicy]=useState<{server_id:string;auto_start:boolean}|null>(null);
  const [launchArgsSaved,setLaunchArgsSaved]=useState<ServerLaunchArguments|null>(null);
  const [launchArgsDraft,setLaunchArgsDraft]=useState({jvm_args:'',server_args:''});
  const [launchArgsError,setLaunchArgsError]=useState('');
  const [exitReports,setExitReports]=useState<Record<string,ServerExitReport>>({});
  const [loaders,setLoaders]=useState<LoaderVersion[]>([]);
  const [softwareError,setSoftwareError]=useState('');
  const [draft,setDraft]=useState<Draft>({name:'',root:'',game_version:'',loader:'fabric',loader_version:'',java_path:'java',memory_mb:4096,eula_accepted:false});
  const [velocityReleases,setVelocityReleases]=useState<string[]>([]);
  const [velocityConfig,setVelocityConfig]=useState<VelocityConfig|null>(null);
  const [velocityBackends,setVelocityBackends]=useState<VelocityBackend[]>([]);
  const [velocityTry,setVelocityTry]=useState<string[]>([]);
  const [velocityError,setVelocityError]=useState('');
  const [step,setStep]=useState(0);
  const [busy,setBusy]=useState(false);
  const [busyText,setBusyText]=useState('');
  const restartWaiting=useRef(new Map<string,RestartWait>());
  const [restartViews,setRestartViews]=useState<RestartWait[]>([]);
  const restartMounted=useRef(true);
  useEffect(()=>{
    restartMounted.current=true;
    return()=>{
      restartMounted.current=false;
      for(const job of restartWaiting.current.values()){
        job.cancelRequested=true;
        if(job.token)void call('cancel_server_restart',{id:job.id,token:job.token}).catch(()=>{});
      }
    };
  },[]);
  const [message,setMessage]=useState<Notification|null>(null);
  const [online,setOnline]=useState<Record<string,boolean>>({});
  const [consoleLines,setConsoleLines]=useState<Record<string,ConsoleLine[]>>({});
  const [consoleInput,setConsoleInput]=useState('');
  const [consoleSearch,setConsoleSearch]=useState('');
  const [consoleFilter,setConsoleFilter]=useState<ConsoleFilter>('all');
  const [consoleAutoScroll,setConsoleAutoScroll]=useState(true);
  const [commandHistory,setCommandHistory]=useState<Record<string,string[]>>({});
  const [historyCursor,setHistoryCursor]=useState<number|null>(null);
  const consoleViewport=useRef<HTMLDivElement|null>(null);
  const propValues=detailsView.props.status==='ready'||detailsView.props.status==='writing'?detailsView.props.value.values:null;
  const [progress,setProgress]=useState<TaskProgress[]>([]);
  const [serverTab,setServerTab]=useState<'console'|'performance'|'files'|'players'|'config'|'mods'|'plugins'|'proxy'>('console');
  const [fileDirty,setFileDirty]=useState(false);
  const [serverMetrics,setServerMetrics]=useState<ServerMetrics|null>(null);
  const [metricSamples,setMetricSamples]=useState<PerformancePoint[]>([]);
  const [metricsError,setMetricsError]=useState('');
  const installed=detailsView.mods.status==='ready'?detailsView.mods.value:[];
  const [deleteChoice,setDeleteChoice]=useState<'entry'|'archive'|'permanent'|null>(null);
  const [confirmPath,setConfirmPath]=useState('');
  const [permanentUnderstand,setPermanentUnderstand]=useState(false);
  const [importOpen,setImportOpen]=useState(false);
  const [importFolder,setImportFolder]=useState('');
  const [importPreview,setImportPreview]=useState<ImportPreview|null>(null);
  const [importInput,setImportInput]=useState<ImportServerInput>({folder:'',name:'',game_version:'',loader:'fabric',loader_version:'',java_path:'java',memory_mb:4096,launch_kind:'jar',launch_target:''});
  const [backups,setBackups]=useState<BackupRecord[]>([]);
  const [backupTargetId,setBackupTargetId]=useState('');
  const [backupPolicy,setBackupPolicy]=useState<BackupPolicy|null>(null);
  const [backupStatus,setBackupStatus]=useState<BackupStatus|null>(null);
  const [showAllBackups,setShowAllBackups]=useState(false);
  const [mirrorPolicy,setMirrorPolicy]=useState<MirrorPolicy|null>(null);
  const [mirrorDirty,setMirrorDirty]=useState(false);
  const [externalZip,setExternalZip]=useState('');
  const [externalPreview,setExternalPreview]=useState<ExternalBackupPreview|null>(null);
  const [confirmName,setConfirmName]=useState('');
  const [playitTargetId,setPlayitTargetId]=useState('');
  const [playitLink,setPlayitLink]=useState<PlayitServerLink|null>(null);
  const [playitAddress,setPlayitAddress]=useState('');
  const [playitAgent,setPlayitAgent]=useState<PlayitAgentStatus|null>(null);
  const [playitLogs,setPlayitLogs]=useState<PlayitAgentLogTail|null>(null);
  const [playitPublicStatus,setPlayitPublicStatus]=useState<PlayitPublicStatus|null>(null);
  const [playitAck,setPlayitAck]=useState(false);
  const [playitAutoPolicy,setPlayitAutoPolicy]=useState<PlayitAutoPolicy|null>(null);
  const [playitAutoDraft,setPlayitAutoDraft]=useState({auto_start:false,auto_stop:false});
  const [playitAutoReport,setPlayitAutoReport]=useState<PlayitAutoReport|null>(null);

  const [filters,setFilters]=useState<SearchFilters>(initialFilter);
  const [searchNonce,setSearchNonce]=useState(0);
  const [searchLoading,setSearchLoading]=useState(false);
  const [searchResults,setSearchResults]=useState<ModSearchResults>({hits:[],total_hits:0});
  const [chosenMod,setChosenMod]=useState<ModHit|null>(null);
  const [modVersions,setModVersions]=useState<ModVersion[]>([]);
  const [modVersionsLoading,setModVersionsLoading]=useState(false);
  const [modTargetId,setModTargetId]=useState('');
  const [modPlan,setModPlan]=useState<ModPlan|null>(null);
  const [rootModVersion,setRootModVersion]=useState('');

  const [pluginFilters,setPluginFilters]=useState<SearchFilters>(initialFilter);
  const [pluginNonce,setPluginNonce]=useState(0);
  const [pluginSearchLoading,setPluginSearchLoading]=useState(false);
  const [pluginSearchError,setPluginSearchError]=useState('');
  const [pluginResults,setPluginResults]=useState<{hits:PluginHit[];total_hits:number}>({hits:[],total_hits:0});
  const [chosenPlugin,setChosenPlugin]=useState<PluginHit|null>(null);
  const [pluginVersions,setPluginVersions]=useState<PluginVersion[]>([]);
  const [pluginVersionsLoading,setPluginVersionsLoading]=useState(false);
  const [plugins]=useState(()=>new PluginDetails(call));
  const pluginView=useSyncExternalStore(plugins.subscribe,plugins.getSnapshot);
  useLayoutEffect(()=>plugins.activate(),[plugins]);
  const pluginTargetId=pluginView.scope.serverId;
  const installedPlugins=pluginView.list.status==='ready'?pluginView.list.value:[];
  const pluginUpdates=pluginView.updates.status==='ready'?pluginView.updates.value:[];
  const pluginUpdatesLoading=pluginView.updates.status==='loading';
  const pluginPlan=pluginView.plan.status==='ready'?pluginView.plan.value:null;
  const detailPluginList=pluginView.detail.scope===detailsView.scope?pluginView.detail.list:null;
  const [pluginInstalledTab,setPluginInstalledTab]=useState<'discover'|'installed'>('discover');

  const [packSource,setPackSource]=useState<'modrinth'|'local'>('modrinth');
  const [packFilters,setPackFilters]=useState<SearchFilters>(initialFilter);
  const [packSearchNonce,setPackSearchNonce]=useState(0);
  const [packResults,setPackResults]=useState<PackSearchResults>({hits:[],total_hits:0});
  const [packSearchError,setPackSearchError]=useState('');
  const [chosenPack,setChosenPack]=useState<PackProject|null>(null);
  const [packVersionsLoading,setPackVersionsLoading]=useState(false);
  const [packVersionsError,setPackVersionsError]=useState('');
  const packVersionRequest=useRef(0);
  const [packReference,setPackReference]=useState('');
  const [packVersions,setPackVersions]=useState<PackVersionInfo[]>([]);
  const [packVersionId,setPackVersionId]=useState('');
  const [packSearchLoading,setPackSearchLoading]=useState(false);
  const [packTargetId,setPackTargetId]=useState('');
  const [packPath,setPackPath]=useState('');
  const [packPreview,setPackPreview]=useState<PackPreview|null>(null);
  const [packOptional,setPackOptional]=useState<string[]>([]);

  useEffect(()=>{
    let active=true;
    call<UpdateCheck|null>('get_last_update_check')
      .then(report=>{if(active&&report)setUpdateCheck(report);}).catch(()=>{});
    return()=>{active=false;};
  },[]);
  useEffect(()=>{
    if(page!=='about'&&!installDialog)return;
    let active=true;
    void call<UpdateInstallReadiness>('update_install_readiness')
      .then(result=>{if(active)setInstallReadiness(result);})
      .catch(error=>{if(active)setInstallReadiness({enabled:false,reason:errorText(error),channel:'public',running_servers:0});});
    return()=>{active=false;};
  },[page,installDialog]);
  useEffect(()=>{
    let active=true;let cleanup:(()=>void)|undefined;
    void subscribe<UpdateInstallProgress>('mobs:update-install-progress',progress=>{
      if(active)setInstallProgress(progress);
    }).then(stop=>{if(active)cleanup=stop;else stop();}).catch(()=>{});
    return()=>{active=false;cleanup?.();};
  },[]);
  async function refreshRecoveryPoints(){
    setRecoveryBusy(true);setRecoveryError('');
    try {setRecoveryPoints(await call<UpdateRecoveryPoint[]>('list_update_recovery_points'));}
    catch(error){setRecoveryError(errorText(error));}
    finally{setRecoveryBusy(false);}
  }
  async function createRecoveryPoint(){
    setRecoveryBusy(true);setRecoveryError('');
    try {await call<UpdateRecoveryPoint>('create_manual_recovery_point');setRecoveryPoints(await call<UpdateRecoveryPoint[]>('list_update_recovery_points'));}
    catch(error){setRecoveryError(errorText(error));}
    finally{setRecoveryBusy(false);}
  }
  async function openRecoveryFolder(){
    try {await call<void>('open_update_recovery_folder');}
    catch(error){setRecoveryError(errorText(error));}
  }
  useEffect(()=>{if(page==='about')void refreshRecoveryPoints();},[page]);
  async function showInstallDialog(){
    setInstallDialog(true);setInstallApproved(false);setInstallError('');setInstallProgress(null);setInstallReadiness(null);
    try {setInstallReadiness(await call<UpdateInstallReadiness>('update_install_readiness'));}
    catch(error){setInstallError(errorText(error));}
  }
  async function confirmSignedUpdate(){
    if(!installApproved||!installReadiness?.enabled||!updateCheck?.release_tag||installBusy)return;
    const tag=updateCheck.release_tag;
    setInstallBusy(true);setInstallError('');setInstallProgress(null);
    try {
      await call<void>('install_signed_update',{tag});
      // On Linux the native updater restarts the application; Windows launches the installer.
    } catch(error){setInstallError(errorText(error));}
    finally {setInstallBusy(false);}
  }
  async function checkApplicationUpdate(){
    setUpdateChecking(true);setUpdateHidden(false);
    try {setUpdateCheck(await call<UpdateCheck>('check_for_updates'));}
    catch {setUpdateCheck(null);}
    finally {setUpdateChecking(false);}
  }
  async function skipApplicationUpdate(){
    const tag=updateCheck?.release_tag;
    if(!tag)return;
    try{
      await call('skip_update_version',{tag});
      setUpdateCheck(current=>current?{...current,skipped:true}:current);
      setSettings(current=>current?{...current,skipped_update_tag:tag}:current);
    }catch(error){notify(errorText(error));}
  }
  async function openUpdateRelease(){
    const url=updateCheck?.release_url;
    if(!url)return;
    // Reject any unexpected external URL even if a feed response was malformed.
    const parsed=new URL(url);
    if(parsed.protocol!=='https:'||parsed.hostname!=='github.com'||!/^\/omerk-c\/MOBS-OSS\/releases\/tag\/[A-Za-z0-9._+\-]+$/.test(parsed.pathname))return;
    try {await openUrl(url);}catch(error){notify(errorText(error));}
  }
  const latestPackTask=progress.find(item=>item.id.startsWith('modpack-'));
  const selectedPackServer=servers.find(s=>s.id===packTargetId);
  const selected=useMemo(()=>servers.find(s=>s.id===selectedId)||null,[servers,selectedId]);
  const visibleBackups=useMemo(()=>backups.filter(record=>showAllBackups||!backupTargetId||record.server_id===backupTargetId),[backups,showAllBackups,backupTargetId]);
  const modTarget=servers.find(s=>s.id===modTargetId)||null;
  const pluginTarget=servers.find(s=>s.id===pluginTargetId&&isPluginServer(s))||null;
  const pluginListReady=Boolean(pluginTarget&&plugins.canUseList(pluginView.scope,pluginView.list));
  const canInstall=Boolean(modTarget && isModdedServer(modTarget) && filters.game_version && filters.game_version===modTarget.game_version && (!filters.loader||filters.loader===modTarget.loader));
  const runningCount=servers.filter(s=>online[s.id]).length;
  const currentConsoleLines=consoleLines[selectedId]||[];
  const visibleConsoleLines=useMemo(()=>{
    const needle=consoleSearch.trim().toLocaleLowerCase();
    return (consoleLines[selectedId]||[]).filter(line=>{
      if(consoleFilter==='issues' && line.stream!=='stderr' && !/\b(error|warn|failed|exception|fatal)\b/i.test(line.line))return false;
      if(consoleFilter==='stdout' && line.stream!=='stdout')return false;
      if(consoleFilter==='stderr' && line.stream!=='stderr')return false;
      return !needle || line.line.toLocaleLowerCase().includes(needle);
    });
  },[consoleLines,selectedId,consoleSearch,consoleFilter]);
  const notify=(text:string,kind:Notification['kind']='error')=>setMessage({text,kind});
  async function copyConsoleLogs(){
    if(!visibleConsoleLines.length)return;
    const content=visibleConsoleLines.map(line=>{
      const timestamp=new Date(line.timestamp_ms).toLocaleTimeString(language==='tr'?'tr-TR':'en-GB',{hour12:false});
      return `[${timestamp}] ${line.line}`;
    }).join('\n');
    try{
      if(!navigator.clipboard?.writeText)throw new Error('Clipboard API unavailable');
      await navigator.clipboard.writeText(content);
      notify(t('consoleCopySuccess'),'success');
    }catch{
      // WebKit/GTK may not expose the async Clipboard API in all desktop environments.
      const input=document.createElement('textarea');
      input.value=content;
      input.setAttribute('readonly','');
      input.style.position='fixed';input.style.opacity='0';
      document.body.appendChild(input);
      input.focus();input.select();
      let copied=false;
      try{copied=document.execCommand('copy');}catch{/* report failure below */}
      input.remove();
      notify(t(copied?'consoleCopySuccess':'consoleCopyFailed'),copied?'success':'error');
    }
  }

  const mayLeaveFiles=()=>!fileDirty||window.confirm(t('filesChanged'));
  function selectServer(id:string){
    if(id===details.getSnapshot().scope.serverId)return true;
    if(!mayLeaveFiles())return false;
    return details.select(id,()=>window.confirm(t('propertiesUnsaved')));
  }
  const refreshServers=useCallback(async(removedId?:string)=>{
    const list=await call<Server[]>('list_servers');setServers(list);
    const current=details.getSnapshot().scope.serverId;
    if(!list.some(s=>s.id===current)){
      // A confirmed removal already warned about unsaved changes. Otherwise
      // keep the unavailable server's draft detached from every remaining
      // server unless the user explicitly agrees to discard it.
      details.select(list[0]?.id||'',()=>current===removedId||window.confirm(translate(languageRef.current,'propertiesServerGone')));
    }
  },[details]);
  const refreshArchives=useCallback(async()=>{
    setArchives(await call<ArchivedServer[]>('list_archived_servers'));
  },[]);
  const refreshBackups=useCallback(async()=>{setBackups(await call<BackupRecord[]>('list_backups'));},[]);
  useEffect(()=>{
    if(page==='playit' && !playitTargetId && servers.length) {
      setPlayitTargetId(selectedId||servers[0].id);
    }
  },[page,playitTargetId,selectedId,servers]);
  useEffect(()=>{
    setPlayitLink(null);setPlayitAddress('');setPlayitAgent(null);setPlayitLogs(null);setPlayitPublicStatus(null);setPlayitAck(false);
    setPlayitAutoPolicy(null);setPlayitAutoReport(null);setPlayitAutoDraft({auto_start:false,auto_stop:false});
    if(!playitTargetId)return;
    let active=true;
    call<PlayitServerLink>('playit_server_link',{serverId:playitTargetId})
      .then(link=>{if(active){setPlayitLink(link);setPlayitAddress(link.public_address);}})
      .catch(e=>{if(active)notify(errorText(e));});
    call<PlayitAutoPolicy>('playit_auto_policy',{serverId:playitTargetId})
      .then(policy=>{if(active){setPlayitAutoPolicy(policy);setPlayitAutoDraft({auto_start:policy.auto_start,auto_stop:policy.auto_stop});}})
      .catch(e=>{if(active)notify(errorText(e));});
    call<PlayitAutoReport>('playit_auto_report',{serverId:playitTargetId})
      .then(report=>{if(active)setPlayitAutoReport(report);}).catch(()=>{});
    return()=>{active=false;};
  },[playitTargetId]);
  useEffect(()=>{
    if(page!=='playit'||!playitTargetId)return;
    let active=true;
    const timer=window.setInterval(()=>{
      call<PlayitAutoReport>('playit_auto_report',{serverId:playitTargetId})
        .then(report=>{if(active)setPlayitAutoReport(report);}).catch(()=>{});
    },5000);
    return()=>{active=false;window.clearInterval(timer);};
  },[page,playitTargetId]);
  const refreshVersions=useCallback(async()=>{
    const data=await call<GameVersions>('minecraft_versions');setVersions(data);
    setDraft(old=>old.loader==='velocity'?old:{...old,game_version:old.game_version||data.versions.find(v=>v.type==='release')?.id||''});
  },[]);
  useEffect(()=>{
    let active=true;
    call<Settings>('get_settings').then(cfg=>{if(!active)return;setSettings(cfg);setDraft(d=>({...d,root:cfg.server_directory,java_path:cfg.java_path,memory_mb:cfg.memory_mb}));})
      .catch(e=>{if(active)notify(errorText(e));});
    call<Server[]>('list_servers').then(list=>{if(!active)return;setServers(list);details.select(list[0]?.id||'');}).catch(e=>{if(active)notify(errorText(e));});
    call<ArchivedServer[]>('list_archived_servers').then(items=>{if(active)setArchives(items);}).catch(e=>{if(active)notify(errorText(e));});
    call<BackupRecord[]>('list_backups').then(items=>{if(active)setBackups(items);}).catch(e=>{if(active)notify(errorText(e));});
    call<GameVersions>('minecraft_versions').then(data=>{if(!active)return;setVersions(data);setDraft(d=>d.loader==='velocity'?d:{...d,game_version:data.versions.find(v=>v.type==='release')?.id||''});}).catch(e=>{if(active)notify(errorText(e));});
    call<JavaRuntime[]>('detect_java').then(list=>{if(active)setJavaList(list);}).catch(()=>{});
    return()=>{active=false;};
  },[]);
  useEffect(()=>{
    setMirrorDirty(false);
    if(!backupTargetId){setBackupPolicy(null);setBackupStatus(null);setMirrorPolicy(null);return;}
    let active=true;
    setBackupStatus(null);
    call<BackupPolicy>('get_backup_policy',{serverId:backupTargetId}).then(p=>{if(active)setBackupPolicy(p);}).catch(e=>{if(active)notify(errorText(e));});
    call<BackupStatus>('get_backup_status',{serverId:backupTargetId}).then(status=>{if(active)setBackupStatus(status);}).catch(e=>{if(active)notify(errorText(e));});
    call<MirrorPolicy>('get_mirror_policy',{serverId:backupTargetId}).then(p=>{if(active)setMirrorPolicy(p);}).catch(e=>{if(active)notify(errorText(e));});
    return()=>{active=false;};
  },[backupTargetId]);
  useEffect(()=>{
    if(page!=='backups'||!backupTargetId)return;
    let active=true;
    const timer=window.setInterval(()=>{
      call<BackupStatus>('get_backup_status',{serverId:backupTargetId})
        .then(status=>{if(active)setBackupStatus(status);}).catch(()=>{});
    },10000);
    return()=>{active=false;window.clearInterval(timer);};
  },[page,backupTargetId]);
  useEffect(()=>{
    if(draft.loader!=='velocity')return;
    let active=true;
    call<string[]>('velocity_versions').then(list=>{
      if(!active)return;
      setVelocityReleases(list);
      setDraft(current=>current.loader==='velocity' && !list.includes(current.game_version)
        ? {...current,game_version:list[0]||''}:current);
    }).catch(e=>{if(active){setSoftwareError(errorText(e));setVelocityReleases([]);}});
    return()=>{active=false;};
  },[draft.loader]);
  useEffect(()=>{
    if(!selected || selected.loader!=='velocity'){
      setVelocityConfig(null);setVelocityBackends([]);setVelocityTry([]);setVelocityError('');return;
    }
    let active=true;
    setVelocityConfig(null);setVelocityError('');
    call<VelocityConfig>('get_velocity_config',{serverId:selected.id}).then(config=>{
      if(!active)return;
      setVelocityConfig(config);setVelocityBackends(config.backends);setVelocityTry(config.try_order);
    }).catch(e=>{if(active)setVelocityError(errorText(e));});
    return()=>{active=false;};
  },[selectedId,selected?.loader]);
  async function refreshVelocityConfig(){
    if(!selected || selected.loader!=='velocity')return;
    try{
      const config=await call<VelocityConfig>('get_velocity_config',{serverId:selected.id});
      setVelocityConfig(config);setVelocityBackends(config.backends);setVelocityTry(config.try_order);setVelocityError('');
    }catch(e){setVelocityError(errorText(e));}
  }
  async function saveVelocityConfig(){
    if(!selected || selected.loader!=='velocity'||!velocityConfig?.initialized||online[selected.id])return;
    await guarded(async()=>{
      const config=await call<VelocityConfig>('save_velocity_backends',{
        serverId:selected.id,backends:velocityBackends,tryOrder:velocityTry,
        expectedFingerprint:velocityConfig.fingerprint,
      });
      setVelocityConfig(config);setVelocityBackends(config.backends);setVelocityTry(config.try_order);
    },t('saved'));
  }
  useEffect(()=>{
    if(!draft.game_version){setLoaders([]);setSoftwareError('');return;}
    let active=true;setLoaders([]);setSoftwareError('');setDraft(d=>({...d,loader_version:''}));
    call<LoaderVersion[]>('available_loaders',{loader:draft.loader,gameVersion:draft.game_version})
      .then(list=>{if(active){setLoaders(list);setSoftwareError('');setDraft(d=>({...d,loader_version:list.find(x=>x.stable)?.version||list[0]?.version||''}));}})
      .catch(e=>{if(active){setSoftwareError(errorText(e));setLoaders([]);}});
    return()=>{active=false;};
  },[draft.game_version,draft.loader]);
  useEffect(()=>{
    let unsub1:(()=>void)|undefined;let unsub2:(()=>void)|undefined;let unsub3:(()=>void)|undefined;let unsub4:(()=>void)|undefined;let alive=true;
    subscribe<ConsoleLine>('mobs:console',line=>setConsoleLines(prev=>({...prev,[line.id]:mergeConsoleLines(prev[line.id]||[],[line])})))
      .then(fn=>{if(alive)unsub1=fn;else fn();}).catch(()=>{});
    subscribe<TaskProgress>('mobs:installation',item=>setProgress(prev=>[item,...prev.filter(p=>p.id!==item.id)].slice(0,25)))
      .then(fn=>{if(alive)unsub2=fn;else fn();}).catch(()=>{});
    subscribe<BackupRecord>('mobs:backup-created',(record)=>{
        if(!alive)return;
        void refreshBackups();
        void call<MirrorPolicy>('get_mirror_policy',{serverId:record.server_id})
          .then(policy=>setMirrorPolicy(old=>old?.server_id===policy.server_id?policy:old)).catch(()=>{});
      })
      .then(fn=>{if(alive)unsub3=fn;else fn();}).catch(()=>{});
    subscribe<BackupStatus>('mobs:backup-status',status=>{
      if(!alive)return;
      setBackupStatus(old=>old?.server_id===status.server_id?status:old);
      if(status.last_result==='error')notify(`${t('backupFailed')}: ${status.last_error||''}`);
    }).then(fn=>{if(alive)unsub4=fn;else fn();}).catch(()=>{});
    return()=>{alive=false;unsub1?.();unsub2?.();unsub3?.();unsub4?.();};
  },[]);
  useEffect(()=>{
    let active=true;
    let unsubscribe:(()=>void)|undefined;
    void call<ServerExitReport[]>('get_server_exit_reports').then(items=>{
      if(active)setExitReports(Object.fromEntries(items.map(item=>[item.server_id,item])));
    }).catch(()=>{});
    void subscribe<ServerExitReport>('mobs:server-exit',item=>{
      if(!active)return;
      setExitReports(old=>({...old,[item.server_id]:item}));
      if(settingsRef.current?.notify!==false) {
        const locale=languageRef.current;
        setMessage({kind:'error',text:`${translate(locale,'crashToast')} · ${serversRef.current.find(server=>server.id===item.server_id)?.name||item.server_id}`});
      }
    }).then(stop=>{if(active)unsubscribe=stop;else stop();}).catch(()=>{});
    return()=>{active=false;unsubscribe?.();};
  },[]);
  // Switching between a game server and a proxy must not leave an invalid tab open.
  useEffect(()=>{setServerTab('console');},[selectedId]);
  useEffect(()=>{setJavaPathEdit(selected?.java_path||'');},[selectedId,selected?.java_path]);
  useEffect(()=>{
    if(!selected?.java_path){setJavaCheck(null);setJavaCheckError('');setJavaCheckLoading(false);return;}
    let active=true;
    setJavaCheck(null);setJavaCheckError('');setJavaCheckLoading(true);
    void call<JavaCompatibility>('server_java_compatibility',{id:selected.id})
      .then(result=>{if(active)setJavaCheck(result);})
      .catch(err=>{if(active)setJavaCheckError(errorText(err));})
      .finally(()=>{if(active)setJavaCheckLoading(false);});
    return()=>{active=false;};
  },[selectedId,selected?.game_version,selected?.java_path,javaCheckNonce]);
  useEffect(()=>{
    if(page!=='servers'||!selectedId)return;
    let active=true;
    call<ConsoleLine[]>('get_console_history',{id:selectedId})
      .then(history=>{if(active)setConsoleLines(prev=>({...prev,[selectedId]:mergeConsoleLines(prev[selectedId]||[],history)}));})
      .catch(e=>{if(active)notify(errorText(e));});
    return()=>{active=false;};
  },[page,selectedId]);
  useEffect(()=>{
    setHistoryCursor(null);setConsoleInput('');
  },[selectedId]);
  useEffect(()=>{
    if(page==='servers' && serverTab==='console' && consoleAutoScroll && consoleViewport.current){
      consoleViewport.current.scrollTop=consoleViewport.current.scrollHeight;
    }
  },[page,serverTab,selectedId,consoleAutoScroll,visibleConsoleLines]);
  useEffect(()=>{
    if(!servers.length){setOnline({});return;}
    let active=true;
    const poll=()=>Promise.all(servers.map(async s=>({id:s.id,up:await call<boolean>('server_status',{id:s.id}).catch(()=>false)})))
      .then(rows=>{if(active)setOnline(Object.fromEntries(rows.map(row=>[row.id,row.up])));});
    void poll();const timer=window.setInterval(poll,2500);
    return()=>{active=false;window.clearInterval(timer);};
  },[servers]);
  useEffect(()=>{
    if(page!=='servers'||serverTab!=='performance'||!selectedId)return;
    let active=true;
    let polling=false;
    setServerMetrics(null);setMetricSamples([]);setMetricsError('');
    const poll=async()=>{
      if(polling)return;
      polling=true;
      try{
        const sample=await call<ServerMetrics>('server_metrics',{id:selectedId});
        if(!active)return;
        setServerMetrics(sample);
        setMetricsError('');
        if(!sample.running){setMetricSamples([]);return;}
        if(sample.memory_bytes!==null){
          setMetricSamples(prev=>[...prev,{
            timestamp:sample.sampled_at_ms,
            cpu:sample.cpu_percent,
            memoryMiB:sample.memory_bytes!/1048576,
          }].slice(-30));
        }
      }catch(error){if(active){setMetricsError(errorText(error));setServerMetrics(null);}}
      finally{polling=false;}
    };
    void poll();
    const timer=window.setInterval(()=>void poll(),2000);
    return()=>{active=false;window.clearInterval(timer);};
  },[page,serverTab,selectedId]);
  useEffect(()=>{
    setServerAutostartPolicy(null);
    if(!selected)return;
    let active=true;
    call<{server_id:string;auto_start:boolean}>('get_server_autostart',{serverId:selected.id})
      .then(policy=>{if(active)setServerAutostartPolicy(policy);})
      .catch(error=>{if(active)notify(errorText(error));});
    return()=>{active=false;};
  },[selectedId,selected?.id]);
  useEffect(()=>{
    setLaunchArgsSaved(null);setLaunchArgsDraft({jvm_args:'',server_args:''});setLaunchArgsError('');
    if(!selected)return;
    let active=true;
    void call<ServerLaunchArguments>('get_server_launch_arguments',{serverId:selected.id})
      .then(value=>{if(active){setLaunchArgsSaved(value);setLaunchArgsDraft({jvm_args:value.jvm_args,server_args:value.server_args});}})
      .catch(error=>{if(active)setLaunchArgsError(errorText(error));});
    return()=>{active=false;};
  },[selectedId,selected?.id]);
  useLayoutEffect(()=>{
    plugins.setDetail(selected&&isPluginServer(selected)?detailsView.scope:null);
  },[plugins,detailsView.scope,selected?.id,selected?.loader]);
  useEffect(()=>{
    if(page!=='mods')return;
    let active=true;setSearchLoading(true);
    const timer=window.setTimeout(()=>{
      call<ModSearchResults>('search_mods',{filters}).then(results=>{if(active)setSearchResults(results);})
        .catch(e=>{if(active)notify(errorText(e));}).finally(()=>{if(active)setSearchLoading(false);});
    },filters.query?300:100);
    return()=>{active=false;window.clearTimeout(timer);};
  },[page,filters,searchNonce]);
  useEffect(()=>{
    if(!chosenMod){setModVersions([]);return;}
    let active=true;setModVersions([]);setModVersionsLoading(true);
    call<ModVersion[]>('list_mod_versions',{
      projectId:chosenMod.project_id,gameVersion:filters.game_version,loader:filters.loader,
    }).then(items=>{if(active)setModVersions(items);}).catch(e=>{if(active)notify(errorText(e));})
      .finally(()=>{if(active)setModVersionsLoading(false);});
    return()=>{active=false;};
  },[chosenMod?.project_id,filters.game_version,filters.loader]);

  useEffect(()=>{
    if(page!=='plugins')return;
    let active=true;setPluginSearchLoading(true);setPluginSearchError('');
    const timer=window.setTimeout(()=>{
      call<{hits:PluginHit[];total_hits:number}>('search_plugins',{filters:{...pluginFilters,environment:null}})
        .then(results=>{if(active)setPluginResults(results);})
        .catch(error=>{if(active){setPluginSearchError(errorText(error));setPluginResults({hits:[],total_hits:0});}})
        .finally(()=>{if(active)setPluginSearchLoading(false);});
    },pluginFilters.query?300:100);
    return()=>{active=false;window.clearTimeout(timer);};
  },[page,pluginFilters,pluginNonce]);
  useEffect(()=>{
    if(!chosenPlugin){setPluginVersions([]);return;}
    let active=true;setPluginVersions([]);setPluginVersionsLoading(true);
    call<PluginVersion[]>('list_plugin_versions',{projectId:chosenPlugin.project_id,gameVersion:pluginFilters.game_version,loader:pluginFilters.loader})
      .then(items=>{if(active)setPluginVersions(items);})
      .catch(error=>{if(active)notify(errorText(error));})
      .finally(()=>{if(active)setPluginVersionsLoading(false);});
    return()=>{active=false;};
  },[chosenPlugin?.project_id,pluginFilters.game_version,pluginFilters.loader]);
  useLayoutEffect(()=>{
    const current=plugins.getSnapshot();
    if(!current.scope.serverId)return;
    if(!servers.some(server=>server.id===current.scope.serverId&&isPluginServer(server)))plugins.selectTarget('');
    else void plugins.refreshTarget(current.scope,current.list);
  },[plugins,servers]);

  useEffect(()=>{
    if(page!=='modpacks'||packSource!=='modrinth')return;
    let active=true;
    setPackSearchLoading(true);setPackSearchError('');
    const timer=window.setTimeout(()=>{
      call<PackSearchResults>('search_modrinth_packs',{filters:packFilters})
        .then(items=>{if(active)setPackResults(items);})
        .catch(e=>{if(active){setPackSearchError(errorText(e));setPackResults({hits:[],total_hits:0});}})
        .finally(()=>{if(active)setPackSearchLoading(false);});
    },packFilters.query?350:100);
    return()=>{active=false;window.clearTimeout(timer);};
  },[page,packSource,packFilters,packSearchNonce]);
  async function guarded(action:()=>Promise<void>,success?:string){
    if(busy)return;
    setBusy(true);setBusyText(t('busy'));
    try{await action();if(success)notify(success,'success');}
    catch(e){notify(errorText(e));}
    finally{setBusy(false);setBusyText('');}
  }
  const updateDraft=<K extends keyof Draft>(key:K,value:Draft[K])=>setDraft(d=>({...d,[key]:value}));
  function updateFilter<K extends keyof SearchFilters>(key:K,value:SearchFilters[K]){
    setFilters(f=>({...f,[key]:value,offset:0}));setChosenMod(null);setModPlan(null);
  }
  function resetModFilters(){
    setFilters(initialFilter);setChosenMod(null);setModPlan(null);
  }
  function matchTargetVersion(){
    if(!modTarget||!isModdedServer(modTarget))return;
    setFilters(f=>({...f,game_version:modTarget.game_version,loader:modTarget.loader,offset:0}));
    setChosenMod(null);setModPlan(null);
  }
  async function submitCreate(){
    await guarded(async()=>{
      setBusyText(t('installing'));
      const server=await call<Server>('create_server',{input:draft});await refreshServers();
      selectServer(server.id);setPage('servers');setStep(0);setDraft(d=>({...d,name:'',eula_accepted:false}));
    },t('installed'));
  }
  function syncRestartViews(){
    if(restartMounted.current)setRestartViews(Array.from(restartWaiting.current.values(),job=>({...job})));
  }
  async function cancelRestart(id:string){
    const job=restartWaiting.current.get(id);
    if(!job||job.cancelRequested)return;
    job.cancelRequested=true;syncRestartViews();
    if(!job.token)return; // begin response will cancel before complete is called
    try{
      const canceled=await call<boolean>('cancel_server_restart',{id,token:job.token});
      if(!canceled&&restartMounted.current)notify(job.name+' · '+t('restartTooLate'),'info');
    }catch(error){
      job.cancelRequested=false;syncRestartViews();
      if(restartMounted.current)notify(errorText(error));
    }
  }
  async function requestRestart(server:Server){
    if(busy||restartWaiting.current.has(server.id))return;
    const job:RestartWait={id:server.id,name:server.name,cancelRequested:false};
    restartWaiting.current.set(job.id,job);syncRestartViews();
    try{
      job.token=await call<string>('begin_server_restart',{id:job.id});
      if(job.cancelRequested||!restartMounted.current){
        await call('cancel_server_restart',{id:job.id,token:job.token});
        if(restartMounted.current)notify(job.name+' · '+t('restartCanceled'),'info');
        return;
      }
      await call('complete_server_restart',{id:job.id,token:job.token});
      if(restartMounted.current){
        setOnline(o=>({...o,[job.id]:true}));setJavaCheckNonce(n=>n+1);
        notify(job.name+' · '+t('startedMessage'),'success');
      }
    }catch(error){
      if(job.token)void call('cancel_server_restart',{id:job.id,token:job.token}).catch(()=>{});
      const msg=errorText(error);
      if(restartMounted.current){
        const canceled=msg.includes('MOBS_RESTART_CANCELED');
        const detail=canceled?t('restartCanceled'):
          msg.includes('MOBS_RESTART_BACKUP:')?t('restartBackupFailed')+' '+msg.split('MOBS_RESTART_BACKUP:')[1]:
          msg.includes('MOBS_RESTART_CRASH')?t('restartCrashed'):
          msg.includes('MOBS_RESTART_TIMEOUT')?t('restartTimeout'):
          msg.includes('MOBS_RESTART_PENDING')?t('restartWaiting'):msg;
        notify(job.name+' · '+detail,canceled?'info':'error');
      }
    }finally{
      if(restartWaiting.current.get(job.id)===job)restartWaiting.current.delete(job.id);
      syncRestartViews();
    }
  }
  async function runServer(action:'start'|'stop'|'restart'){
    if(!selected||restartWaiting.current.has(selected.id))return;
    if(action==='restart'){await requestRestart(selected);return;}
    await guarded(async()=>{
      if(action==='start'){await call('start_server',{id:selected.id});setOnline(o=>({...o,[selected.id]:true}));setJavaCheckNonce(n=>n+1);}
      if(action==='stop'){await call('stop_server',{id:selected.id});}
    },action==='stop'?t('stoppedMessage'):t('startedMessage'));
  }
  async function saveProps(){
    const {scope,props}=detailsView;
    if(!selected||selected.id!==scope.serverId||!details.canSave(scope,props))return;
    await guarded(async()=>{
      try{
        const result=await details.save(scope,props);
        if(!details.isActive())return;
        if(result==='saved')notify(selected.name+' · '+t('saved'),'success');
        else if(result==='unchanged')notify(t('unchanged'),'info');
      }catch(error){if(details.isActive())notify(selected.name+' · '+errorText(error));}
    });
  }
  async function removeServer(){
    if(!selected||!deleteChoice)return;
    if(details.getSnapshot().scope.serverId!==selected.id)return;
    if(details.hasDirty()&&!window.confirm(t('propertiesUnsaved')))return;
    const old=selected;
    await guarded(async()=>{
      const result=await call<RemovedServer>('delete_server',{
        id:old.id,confirmation:confirmName,archiveFiles:deleteChoice==='archive',
        deleteFiles:deleteChoice==='permanent',confirmPath:deleteChoice==='permanent'?confirmPath:null,
      });
      await refreshServers(old.id);await refreshArchives();setDeleteChoice(null);setConfirmName('');setConfirmPath('');setPermanentUnderstand(false);
      if(modTargetId===old.id)setModTargetId('');
      if(packTargetId===old.id){setPackTargetId('');setPackPreview(null);setPackVersionId('');}
      if(backupTargetId===old.id){setBackupTargetId('');setBackupPolicy(null);}
      notify(result.archived_path?`${t('archived')} ${result.archived_path}`:deleteChoice==='permanent'?t('permanentlyRemoved'):t('removedMessage'),'success');
    });
  }
  async function restoreServer(item:ArchivedServer){
    if(!window.confirm(`${t('restoreConfirm')}\n${item.name}\n${item.original_path}`))return;
    await guarded(async()=>{
      const server=await call<Server>('restore_archived_server',{id:item.id});
      await refreshServers();await refreshArchives();selectServer(server.id);
      notify(t('restoredMessage'),'success');
    });
  }
  async function inspectImport(){
    if(!importFolder.trim())return;
    await guarded(async()=>{
      const preview=await call<ImportPreview>('inspect_existing_server',{folder:importFolder.trim()});
      const first=preview.candidates[0];
      setImportPreview(preview);
      const name=preview.folder.split(/[\\/]/).filter(Boolean).pop()||'Imported server';
      setImportInput({folder:preview.folder,name,game_version:draft.game_version||'',loader:first.loader_hint,
        loader_version:'',java_path:settings?.java_path||'java',memory_mb:settings?.memory_mb||4096,
        launch_kind:first.kind,launch_target:first.target});
    });
  }
  async function chooseImportFolder(){
    try{const result=await fileDialog({multiple:false,directory:true});
      if(typeof result==='string'){setImportFolder(result);setImportPreview(null);}
    }catch(e){notify(errorText(e));}
  }
  async function commitImport(){
    await guarded(async()=>{
      const server=await call<Server>('import_existing_server',{input:importInput});
      await refreshServers();selectServer(server.id);setImportOpen(false);setImportPreview(null);setPage('servers');
    },t('importSuccess'));
  }
  async function makeBackup(){
    if(!backupTargetId)return;
    await guarded(async()=>{
      setBusyText(t('backupNow'));
      await call<BackupRecord>('create_backup',{serverId:backupTargetId});await refreshBackups();
      setBackupStatus(await call<BackupStatus>('get_backup_status',{serverId:backupTargetId}));
      setMirrorPolicy(await call<MirrorPolicy>('get_mirror_policy',{serverId:backupTargetId}));
    },t('backupSuccess'));
  }
  async function saveBackupSchedule(){
    if(!backupPolicy||backupPolicy.server_id!==backupTargetId)return;
    await guarded(async()=>{
      setBackupPolicy(await call<BackupPolicy>('set_backup_policy',{
        serverId:backupTargetId,intervalMinutes:backupPolicy.interval_minutes,keepLast:backupPolicy.keep_last,
        backupOnStop:backupPolicy.backup_on_stop,
      }));
      setBackupStatus(await call<BackupStatus>('get_backup_status',{serverId:backupTargetId}));
    },t('saved'));
  }
  async function deleteStoredBackup(record:BackupRecord){
    if(!window.confirm(`${t('backupDeleteConfirm')}\n${record.server_name}\n${new Date(record.created_at*1000).toLocaleString()}`))return;
    await guarded(async()=>{
      await call('delete_backup',{backupId:record.id});
      await refreshBackups();
      if(backupTargetId===record.server_id)setBackupStatus(await call<BackupStatus>('get_backup_status',{serverId:record.server_id}));
    },t('backupDeleted'));
  }
  async function chooseMirrorFolder(){
    try {
      const path=await fileDialog({multiple:false,directory:true});
      if(typeof path==='string'){setMirrorPolicy(p=>p?{...p,folder:path}:p);setMirrorDirty(true);}
    }catch(e){notify(errorText(e));}
  }
  async function saveMirrorPolicy(){
    if(!mirrorPolicy||mirrorPolicy.server_id!==backupTargetId)return;
    await guarded(async()=>{
      const saved=await call<MirrorPolicy>('set_mirror_policy',{
        serverId:backupTargetId,folder:mirrorPolicy.folder,autoExport:mirrorPolicy.auto_export,
      });
      setMirrorPolicy(saved);setMirrorDirty(false);
    },t('saved'));
  }
  async function exportMirror(record:BackupRecord){
    await guarded(async()=>{
      const path=await call<string>('export_backup',{backupId:record.id});
      setMirrorPolicy(await call<MirrorPolicy>('get_mirror_policy',{serverId:record.server_id}));
      notify(`${t('mirrorExported')}: ${path}`,'success');
    });
  }
  async function chooseExternalZip(){
    try {
      const path=await fileDialog({multiple:false,directory:false,filters:[{name:'MOBS ZIP',extensions:['zip']}]});
      if(typeof path==='string'){setExternalZip(path);setExternalPreview(null);}
    }catch(e){notify(errorText(e));}
  }
  async function inspectExternal(){
    if(!externalZip)return;
    await guarded(async()=>{
      setExternalPreview(await call<ExternalBackupPreview>('inspect_external_backup',{filePath:externalZip}));
    });
  }
  async function restoreExternal(){
    if(!externalPreview)return;
    if(!window.confirm(`${t('mirrorRestoreConfirm')}\n${externalPreview.server_name}\n${externalPreview.file_path}`))return;
    await guarded(async()=>{
      const server=await call<Server>('restore_external_backup',{
        filePath:externalPreview.file_path,expectedSha256:externalPreview.sha256,confirmName:externalPreview.server_name,
      });
      await refreshServers();selectServer(server.id);setExternalPreview(null);setPage('servers');
    },t('backupRestored'));
  }
  async function restoreBackup(record:BackupRecord){
    if(!window.confirm(`${t('backupConfirm')}\n${record.server_name}\n${record.archive_path}`))return;
    await guarded(async()=>{
      const server=await call<Server>('restore_backup',{backupId:record.id});
      await refreshServers();selectServer(server.id);setPage('servers');
    },t('backupRestored'));
  }
  async function removeMod(filename:string){
    const {scope,mods}=detailsView;
    if(!selected||selected.id!==scope.serverId||online[selected.id]||!details.canRemove(scope,mods,filename))return;
    if(!window.confirm(`${t('removeMod')}: ${filename}?`))return;
    await guarded(async()=>{
      try{
        if(await details.remove(scope,mods,filename)&&details.isActive())notify(selected.name+' · '+t('saved'),'success');
      }catch(error){if(details.isActive())notify(selected.name+' · '+errorText(error));}
    });
  }
  async function reviewMod(version:ModVersion){
    if(!canInstall||!modTarget)return;
    await guarded(async()=>{
      const plan=await call<ModPlan>('resolve_mod_install',{serverId:modTarget.id,versionId:version.id});
      setRootModVersion(version.id);setModPlan(plan);
    });
  }
  async function commitModPlan(){
    if(!modPlan||!modTarget||modTarget.id!==modPlan.server_id)return;
    await guarded(async()=>{
      await call<string[]>('install_mod',{serverId:modTarget.id,versionId:rootModVersion,confirmedVersionIds:modPlan.mods.map(m=>m.version_id)});
      await details.refreshModsFor(modTarget.id);
      setModPlan(null);
    },t('installed'));
  }
  function updatePluginFilter<K extends keyof SearchFilters>(key:K,value:SearchFilters[K]){
    setPluginFilters(current=>({...current,[key]:value,offset:0}));setChosenPlugin(null);plugins.clearPlan(pluginView.scope);
  }
  function matchPluginServer(){
    if(!pluginTarget)return;
    setPluginFilters(current=>({...current,game_version:pluginTarget.game_version,loader:pluginTarget.loader,offset:0}));
    setChosenPlugin(null);plugins.clearPlan(pluginView.scope);
  }
  async function reviewPlugin(version:PluginVersion){
    const {scope,list,plan}=pluginView;
    if(!pluginTarget||!chosenPlugin||!pluginVersions.includes(version)||!compatiblePlugin(version,pluginTarget)||online[pluginTarget.id])return;
    if(version.project_id&&version.project_id!==chosenPlugin.project_id)return;
    if(!plugins.canUseList(scope,list))return;
    await guarded(async()=>{await plugins.review(scope,list,plan,version.id,chosenPlugin.project_id);});
  }
  async function commitPlugin(){
    const {scope,list,plan}=pluginView;
    if(!pluginTarget||online[pluginTarget.id]||!plugins.canCommit(scope,list,plan))return;
    await guarded(async()=>{
      try{
        if(await plugins.commit(scope,list,plan)){
          if(plugins.isCurrent(scope))setPluginInstalledTab('installed');
          if(plugins.isActive())notify(pluginTarget.name+' · '+t('installed'),'success');
        }
      }catch(error){if(plugins.isActive())notify(pluginTarget.name+' · '+errorText(error));}
    });
  }
  async function managePlugin(filename:string,action:'enable'|'disable'|'remove'){
    const {scope,list}=pluginView;
    if(!pluginTarget||online[pluginTarget.id]||!plugins.canManage(scope,list,filename,action))return;
    if(action==='remove'&&!window.confirm(`${t('pluginRemoveConfirm')}\n${filename}`))return;
    await guarded(async()=>{
      try{
        if(await plugins.manage(scope,list,filename,action)&&plugins.isActive())notify(pluginTarget.name+' · '+t('saved'),'success');
      }catch(error){if(plugins.isActive())notify(pluginTarget.name+' · '+errorText(error));}
    });
  }
  async function checkPluginUpdates(){
    const {scope,list}=pluginView;
    if(!pluginTarget||busy||!plugins.canUseList(scope,list))return;
    await plugins.checkUpdates(scope,list);
  }
  async function reviewPluginUpdate(update:PluginUpdate){
    const {scope,list,updates,plan}=pluginView;
    if(!pluginTarget||online[pluginTarget.id]||!plugins.canReviewUpdate(scope,list,updates,update))return;
    await guarded(async()=>{
      if(await plugins.reviewUpdate(scope,list,updates,plan,update)&&plugins.isCurrent(scope))setPluginInstalledTab('discover');
    });
  }

  function updatePackFilter<K extends keyof SearchFilters>(key:K,value:SearchFilters[K]){
    setPackFilters(old=>({...old,[key]:value,offset:0}));
    setChosenPack(null);setPackPreview(null);setPackReference('');setPackVersions([]);setPackVersionId('');
  }
  function resetPackFilters(){setPackFilters(initialFilter);setChosenPack(null);setPackPreview(null);setPackReference('');setPackVersions([]);setPackVersionId('');}
  function matchPackTarget(){
    if(!selectedPackServer||!isModdedServer(selectedPackServer))return;
    setPackFilters(old=>({...old,game_version:selectedPackServer.game_version,loader:selectedPackServer.loader,offset:0}));
    setChosenPack(null);setPackPreview(null);setPackReference('');setPackVersions([]);setPackVersionId('');
  }
  function findModpacks(){setPackSearchNonce(n=>n+1);}
  async function loadPackVersions(reference:string,project?:PackProject|null,targetId=packTargetId){
    if(!reference.trim())return;
    const requestId=++packVersionRequest.current;
    setPackReference(reference.trim());
    if(project!==undefined)setChosenPack(project);
    setPackVersions([]);setPackVersionId('');setPackPreview(null);setPackOptional([]);
    setPackVersionsError('');setPackVersionsLoading(true);
    try{
      const list=await call<PackVersionInfo[]>('list_modrinth_pack_versions',{serverId:targetId||null,projectRef:reference.trim()});
      if(requestId!==packVersionRequest.current)return;
      setPackVersions(list);
      setPackVersionId(list.find(v=>v.compatible===true)?.id||'');
    }catch(e){if(requestId===packVersionRequest.current)setPackVersionsError(errorText(e));}
    finally{if(requestId===packVersionRequest.current)setPackVersionsLoading(false);}
  }
  async function inspectPack(){
    if(!packTargetId)return;
    if(packSource==='local'&&!packPath.trim())return;
    if(packSource==='modrinth'&&!packVersionId)return;
    await guarded(async()=>{
      const preview=packSource==='local'
        ?await call<PackPreview>('inspect_modpack',{serverId:packTargetId,archivePath:packPath.trim()})
        :await call<PackPreview>('inspect_remote_modpack',{serverId:packTargetId,versionId:packVersionId});
      setPackPreview(preview);setPackOptional([]);
    });
  }
  async function commitPack(){
    if(!packPreview||packPreview.server_id!==packTargetId||packPreview.conflicts.length>0)return;
    await guarded(async()=>{
      if(packSource==='local'){
        await call<number>('import_modpack',{serverId:packTargetId,archivePath:packPath,confirmedFingerprint:packPreview.fingerprint,selectedOptional:packOptional});
      }else{
        await call<number>('import_remote_modpack',{serverId:packTargetId,versionId:packVersionId,confirmedFingerprint:packPreview.fingerprint,selectedOptional:packOptional});
      }
      await details.refreshModsFor(packTargetId);
      setPackPreview(null);
    },t('packageImported'));
  }
  async function choosePackFile(){
    try{
      const result=await fileDialog({multiple:false,directory:false,filters:[{name:'Modrinth modpacks',extensions:['mrpack']}]});
      if(typeof result==='string'){setPackPath(result);setPackPreview(null);setPackOptional([]);}
    }catch(e){notify(errorText(e));}
  }
  async function saveSettings(event:FormEvent){
    event.preventDefault();if(!settings)return;
    await guarded(async()=>{
      await call('update_settings',{settings});
      setDraft(d=>({...d,root:settings.server_directory,java_path:settings.java_path,memory_mb:settings.memory_mb}));
    },t('saved'));
  }

  async function choosePlayitExecutable(){
    try{
      const file=await fileDialog({multiple:false,directory:false,title:t('playitSelectBinary')});
      if(typeof file==='string' && settings)setSettings({...settings,playit_executable:file});
    }catch(e){notify(errorText(e));}
  }
  async function savePlayitExecutable(){
    if(!settings)return;
    await guarded(async()=>{await call('update_settings',{settings});},t('saved'));
  }
  async function checkPlayitAgent(){
    await guarded(async()=>{
      setPlayitAgent(await call<PlayitAgentStatus>('playit_agent_status',{executable:settings?.playit_executable||'playit'}));
    });
  }
  async function controlPlayit(action:'start'|'stop'|'restart'|'status'){
    if(!playitTargetId||!playitAck)return;
    await guarded(async()=>{
      const result=await call<PlayitAgentStatus>('playit_agent_control',{
        serverId:playitTargetId,action,confirmed:playitAck,executable:settings?.playit_executable||'playit',
      });
      setPlayitAgent(result);
      notify(t('playitCommandSent'),'info');
    });
  }
  async function savePlayitAutomation(){
    if(!playitTargetId||!playitAutoPolicy)return;
    await guarded(async()=>{
      const policy=await call<PlayitAutoPolicy>('playit_set_auto_policy',{
        serverId:playitTargetId,autoStart:playitAutoDraft.auto_start,autoStop:playitAutoDraft.auto_stop,confirmed:playitAck,
      });
      setPlayitAutoPolicy(policy);
      setPlayitAutoDraft({auto_start:policy.auto_start,auto_stop:policy.auto_stop});
    },t('saved'));
  }
  async function loadPlayitLogs(){
    await guarded(async()=>{
      setPlayitLogs(await call<PlayitAgentLogTail>('playit_agent_logs',{executable:settings?.playit_executable||'playit',lines:80}));
    });
  }
  async function loadPlayitPublicStatus(){
    if(!playitTargetId)return;
    await guarded(async()=>{
      setPlayitPublicStatus(null);
      setPlayitPublicStatus(await call<PlayitPublicStatus>('playit_public_status',{serverId:playitTargetId,address:playitAddress||undefined}));
    });
  }
  async function savePlayitAddress(){
    if(!playitTargetId)return;
    await guarded(async()=>{
      const link=await call<PlayitServerLink>('playit_save_address',{
        serverId:playitTargetId,publicAddress:playitAddress,
      });
      setPlayitLink(link);setPlayitAddress(link.public_address);
    },t('saved'));
  }
  const selectedMenu=MENU.find(m=>m.page===page);
  const header=selectedMenu?t(selectedMenu.key):'MOBS';
  return <div className="min-h-screen flex bg-[#121416]">
    <aside className="w-[234px] shrink-0 h-screen sticky top-0 flex flex-col border-r border-[#30343a] bg-[#17191c] px-3 py-5">
      <div className="flex items-center gap-3 px-3 pb-7 pt-1"><div className="w-10 h-10 rounded-lg border border-[#656a73] bg-[#24272c] grid place-items-center font-black text-lg">M</div>
        <div><div className="font-bold tracking-[0.08em] text-lg leading-5">MOBS</div><div className="text-[10px] text-[#898f97] mt-1 tracking-wide">OPEN BUILD SYSTEM</div></div></div>
      <div className="eyebrow px-3 mb-3">{t('workspace')}</div>
      <nav className="flex flex-col gap-1" aria-label="Main navigation">
        {MENU.map(({page:dest,key,icon:Icon})=><button key={dest} onClick={()=>{if(mayLeaveFiles())setPage(dest);}}
          className={`flex items-center gap-3 rounded-lg px-3 py-[11px] text-left ${page===dest?'bg-[#34383e] text-white':'text-[#a2a7af] hover:text-white hover:bg-[#26292e]'} ${dest==='settings'?'mt-6':''}`}>
          <Icon size={17} strokeWidth={1.8}/><span className="text-[13px] font-medium">{t(key)}</span>
          {dest==='servers'&&servers.length>0&&<span className="ml-auto text-[11px] muted">{servers.length}</span>}
        </button>)}
      </nav>
      <div className="mt-auto mx-2 rounded-lg border border-[#363b41] bg-[#1f2226] px-3.5 py-3">
        <div className="flex items-center gap-2 text-[12px] font-semibold"><span className={`w-2 h-2 rounded-full ${runningCount?'bg-[#a5b8a5]':'bg-[#757b84]'}`}/>{runningCount} {t('active')}</div>
        <p className="text-[11px] text-[#8d949d] mt-1">{t('localManagement')}</p></div>
      <div className="px-4 pt-4 text-[11px] text-[#6d747c]">MOBS v0.8.0-rc.9 · {t('preview')}</div>
    </aside>
    <main className="min-w-0 flex-1"><div className="min-h-screen max-w-[1450px] mx-auto">
      <header className="h-[64px] px-8 flex items-center justify-between border-b border-[#2a2d32]">
        <div className="text-[12px] font-medium text-[#8e959c]">{t('workspace')} <span className="mx-2 text-[#555a61]">/</span><span className="text-[#cbd0d6]">{header}</span></div>
        <span className="text-[11px] text-[#8d929a]">Minecraft Java Edition</span>
      </header>
      <div className="px-8 py-8 pb-20">
        {message&&<div role="alert" className={`mb-6 rounded-lg border px-4 py-3 flex items-start gap-3 text-[13px] ${message.kind==='error'?'border-[#78534f] bg-[#302321] text-[#f0c3bc]':'border-[#4b5756] bg-[#242d2c] text-[#c8d8d3]'}`}>
          <span className="flex-1">{message.kind==='error'?(()=>{const info=explainError(message.text,language);return <span className="block">
            <strong className="block">{info.summary}</strong><span className="block mt-1">{info.nextStep}</span>
            <details className="mt-2 text-[11px]"><summary className="cursor-pointer">{t('errorTechnical')}</summary><code className="block mt-1 whitespace-pre-wrap break-all">{info.detail}</code></details>
          </span>;})():message.text}</span><button aria-label="Dismiss notification" onClick={()=>setMessage(null)}><X size={17}/></button></div>}

        {updateCheck?.status==='available'&&!updateCheck.skipped&&!updateHidden&&<section role="status" className="mb-6 rounded-xl border border-[#5a6570] bg-[#202832] p-4">
          <div className="flex items-start gap-3"><Download size={18} className="shrink-0 mt-0.5 text-[#c7d7e7]"/><div className="flex-1 min-w-0">
            <div className="font-semibold">{t('updateAvailable')}: {updateCheck.latest_version}</div>
            <p className="muted mt-1 text-[12px]">{t('updateNoAuto')}</p>
            {updateCheck.notes&&<p className="mt-2 max-h-24 overflow-y-auto whitespace-pre-wrap break-words text-[11px] text-[#b2bec9]">{updateCheck.notes}</p>}
            <div className="flex gap-2 flex-wrap mt-3">
              {updateCheck.release_url&&<button type="button" className="btn btn-primary" onClick={()=>void openUpdateRelease()}><ExternalLink size={14}/>{t('updateRelease')}</button>}
              <button type="button" className="btn" onClick={()=>void showInstallDialog()}><ShieldCheck size={14}/>{t('updateInstallButton')}</button>
              <button type="button" className="btn" onClick={()=>setUpdateHidden(true)}>{t('updateLater')}</button>
              <button type="button" className="btn btn-quiet" onClick={()=>void skipApplicationUpdate()}>{t('updateSkip')}</button>
            </div>
          </div><button type="button" aria-label="Dismiss update notification" onClick={()=>setUpdateHidden(true)}><X size={16}/></button></div>
        </section>}
        {page==='dashboard'&&<>
          <ShellTitle title={t('dashTitle')} description={t('dashLead')} right={<button className="btn btn-primary" onClick={()=>setPage('create')}><Plus size={16}/>{t('newServer')}</button>}/>
          <div className="grid grid-cols-3 gap-4 mb-7">
            {([{label:'totalServers',value:servers.length,icon:ServerIcon},{label:'runningServers',value:runningCount,icon:Activity},{label:'javaRuntimes',value:javaList.length,icon:Code2}] as const).map(({label,value,icon:Icon})=><div className="panel p-5" key={label}>
              <div className="flex justify-between muted items-center text-[12px]"><span>{t(label)}</span><Icon size={18}/></div><div className="text-3xl mt-5 font-semibold">{value}</div></div>)}
          </div>
          <div className="flex justify-between items-center mb-3"><h2 className="section-title">{t('servers')}</h2><button className="btn btn-quiet" onClick={()=>setPage('servers')}>{t('allServers')} <ArrowRight size={15}/></button></div>
          {servers.length?<div className="panel divide-y divide-[#34373c]">{servers.map(s=><button key={s.id} onClick={()=>{if(selectServer(s.id))setPage('servers');}}
            className="w-full flex items-center gap-4 px-5 py-4 hover:bg-[#272b30] text-left"><div className="p-3 bg-[#2b2f35] rounded-lg"><ServerIcon size={19}/></div>
            <div className="flex-1"><div className="font-semibold">{s.name}</div><p className="text-[12px] muted mt-1">{s.game_version} · {s.loader}</p></div>
            <span className="pill">{online[s.id]?t('started'):t('stopped')}</span><ArrowRight size={17} className="muted"/></button>)}</div>:
            <Empty icon={ServerIcon} title={t('noServers')} text={t('noServersLead')}
              action={<button className="btn btn-primary" onClick={()=>setPage('create')}><Plus size={16}/>{t('create')}</button>}/>}
          {versions?.cached&&<p className="mt-5 text-[12px] muted flex gap-2"><WifiOff size={16}/>{t('cachedVersions')}</p>}
        </>}

        {page==='create'&&<>
          <ShellTitle title={t('createTitle')} description={t('createLead')}/>
          <div className="flex gap-2 mb-6">{(['basics','versionsStep','resources','review'] as const).map((key,i)=><div key={key} className={`flex-1 rounded-md py-3 px-3 border ${step===i?'bg-[#30343a] border-[#818892]':'bg-[#1b1d20] border-[#34383e]'}`}>
            <div className="text-[10px] text-[#9299a2]">{t('step')} {i+1}</div><div className="text-[12px] font-semibold mt-1">{t(key)}</div></div>)}</div>
          <section className="panel max-w-[880px] p-7">
            {step===0&&<div className="space-y-5"><div><label className="label">{t('serverName')}</label><input className="field" value={draft.name} maxLength={64} onChange={e=>updateDraft('name',e.target.value)}/></div>
              <div><label className="label">{t('directory')}</label><input className="field" value={draft.root} onChange={e=>updateDraft('root',e.target.value)}/><p className="muted text-[12px] mt-2">{t('directoryInfo')}</p></div></div>}
            {step===1&&<div className="grid grid-cols-2 gap-5"><div><label className="label">{t(draft.loader==='velocity'?'velocityRelease':'gameVersion')}</label><select className="field" value={draft.game_version} onChange={e=>updateDraft('game_version',e.target.value)}>
                <option value="">{t('chooseVersion')}</option>{draft.loader==='velocity'?velocityReleases.map(v=><option key={v} value={v}>{v}</option>):versions?.versions.map(v=><option key={v.id} value={v.id}>{v.id} {v.type==='snapshot'?'(Snapshot)':''}</option>)}</select></div>
              <div><label className="label">{t('serverSoftware')}</label><select className="field" value={draft.loader} onChange={e=>{
                  const loader=e.target.value as ServerSoftware;
                  const game_version=loader==='velocity'?(velocityReleases[0]||''):(versions?.versions.find(v=>v.type==='release')?.id||'');
                  setDraft(d=>({...d,loader,game_version,loader_version:'',eula_accepted:false}));
                }}>
                <optgroup label={t('softwareStandard')}><option value="vanilla">Vanilla</option></optgroup>
                <optgroup label={t('softwarePlugins')}><option value="paper">Paper</option><option value="spigot">Spigot</option><option value="purpur">Purpur</option></optgroup>
                <optgroup label={t('softwareModded')}><option value="fabric">Fabric</option><option value="forge">Forge</option><option value="neoforge">NeoForge</option><option value="quilt">Quilt</option></optgroup>
                <optgroup label={t('velocityProxyGroup')}><option value="velocity">Velocity</option></optgroup>
              </select></div>
              <div className="col-span-2"><label className="label">{t('softwareBuild')}</label><select className="field" value={draft.loader_version} onChange={e=>updateDraft('loader_version',e.target.value)}>
                <option value="">{t('loaderNone')}</option>{loaders.map(v=><option key={v.version} value={v.version}>{v.version}{v.stable&&draft.loader==='paper'?' · stable':''}</option>)}</select>
                {softwareError&&<p role="alert" className="mt-2 text-[12px] text-[#f0a8a0]">{softwareError}</p>}</div>
              <p className="col-span-2 text-[12px] muted leading-6">{t(draft.loader==='velocity'?'velocityCreateHint':draft.loader==='spigot'?'softwareSpigotHint':draft.loader==='paper'?'softwarePaperHint':draft.loader==='purpur'?'softwarePurpurHint':draft.loader==='vanilla'?'softwareVanillaHint':draft.loader==='quilt'?'softwareQuiltHint':draft.loader==='neoforge'?'softwareNeoForgeHint':'softwareModdedHint')}</p>
              <div className="col-span-2 text-[12px] muted"><p>{t('noCacheInstall')}</p><button className="btn btn-quiet mt-3" onClick={()=>void guarded(async()=>{
                  if(draft.loader==='velocity'){
                    const list=await call<string[]>('velocity_versions');setVelocityReleases(list);
                    setDraft(d=>d.loader==='velocity'?{...d,game_version:list[0]||'',loader_version:''}:d);
                  }else{await refreshVersions();}
                },t('saved'))}><RefreshCw size={15}/>{t('refreshVersions')}</button></div>
            </div>}
            {step===2&&<div className="space-y-5"><div><label className="label">{t('javaPath')}</label><input className="field" value={draft.java_path} onChange={e=>updateDraft('java_path',e.target.value)}/>
                <div className="muted text-[12px] mt-3">{t('detectedJava')}</div><div className="space-y-2 mt-2">
                  {javaList.length?javaList.map(j=><button key={j.path} className="w-full text-left px-4 py-3 border border-line rounded-lg hover:bg-[#2b2e33]" onClick={()=>updateDraft('java_path',j.path)}>
                    Java {j.major}<span className="muted text-[11px] ml-3 break-all">{j.path}</span></button>):<p className="muted text-[12px]">{t('noJava')}</p>}
                </div></div><div><label className="label">{t('memory')} — {draft.memory_mb} MB</label>
                  <input type="range" className="w-full accent-[#b4b9bf]" min={512} max={16384} step={512} value={Math.min(draft.memory_mb,16384)} onChange={e=>updateDraft('memory_mb',Number(e.target.value))}/>
                  <p className="muted text-[11px] mt-1">{t('memoryHelp')}</p></div></div>}
            {step===3&&<><h2 className="section-title mb-5">{t('reviewTitle')}</h2>
              <div className="space-y-3 mb-6">{[[t('serverName'),draft.name],[t(draft.loader==='velocity'?'velocityRelease':'gameVersion'),draft.game_version],[t('serverSoftware'),`${draft.loader} · ${draft.loader_version}`],[t('javaPath'),draft.java_path],[t('memory'),`${draft.memory_mb} MB`],[t('destination'),draft.root]].map(([key,value])=><div key={key} className="flex justify-between gap-5 border-b border-[#33373c] pb-3"><span className="muted">{key}</span><span className="text-right break-all">{value}</span></div>)}</div>
              {draft.loader==='velocity'?<p className="text-[12px] muted mb-4">{t('velocitySecurityHint')}</p>:<div className="bg-[#292b2e] border border-[#494d52] rounded-lg p-4 mb-4 text-[12px]"><div className="font-semibold mb-2 flex gap-2 items-center"><ShieldAlert size={16}/>{t('eulaTitle')}</div>
                <p className="muted leading-6 mb-3">{t('eulaText')}</p><button onClick={()=>void openUrl('https://www.minecraft.net/eula').catch(e=>notify(errorText(e)))} className="underline underline-offset-4">{t('readEula')} <ExternalLink size={12} className="inline"/></button></div>}
              {draft.loader==='spigot'&&<p className="text-[12px] muted mb-4">{t('softwareSpigotHint')}</p>}
              {draft.loader!=='velocity'&&<label className="flex items-start gap-3 text-[12px] cursor-pointer"><input type="checkbox" checked={draft.eula_accepted} onChange={e=>updateDraft('eula_accepted',e.target.checked)}/>{t('acceptEula')}</label>}
            </>}
            <div className="flex justify-between mt-8 pt-6 border-t border-line"><button className="btn" disabled={busy} onClick={()=>step>0?setStep(s=>s-1):setPage('dashboard')}><ArrowLeft size={16}/>{t('back')}</button>
              {step<3?<button className="btn btn-primary" onClick={()=>setStep(s=>s+1)} disabled={busy||(step===0&&(!draft.name.trim()||!draft.root.trim()))||(step===1&&(!draft.game_version||!draft.loader_version))||(step===2&&!draft.java_path.trim())}>{t('continue')} <ArrowRight size={16}/></button>:
                <button className="btn btn-primary" disabled={busy||(draft.loader!=='velocity'&&!draft.eula_accepted)} onClick={()=>void submitCreate()}>{busy?<LoaderCircle className="animate-spin" size={16}/>:<Download size={16}/>} {busy?t('installing'):t('installServer')}</button>}
            </div>
          </section>
        </>}

        {page==='servers'&&<>
          <ShellTitle title={t('serversTitle')} description={t('serversLead')} right={<div className="flex gap-2 flex-wrap"><button className="btn" onClick={()=>{setImportOpen(true);setImportPreview(null);}}><FolderOpen size={16}/>{t('importExisting')}</button><button className="btn btn-primary" onClick={()=>setPage('create')}><Plus size={16}/>{t('newServer')}</button></div>}/>
          {servers.length===0?<Empty icon={ServerIcon} title={t('noManaged')} text={t('noManagedLead')} action={<div className="flex gap-2"><button className="btn" onClick={()=>setImportOpen(true)}>{t('importExisting')}</button><button className="btn btn-primary" onClick={()=>setPage('create')}>{t('create')}</button></div>}/>:
          <div className="grid grid-cols-[245px_minmax(0,1fr)] gap-5"><div className="panel p-3 self-start"><div className="eyebrow px-3 py-3">{t('localServers')}</div>
            {servers.map(s=><button key={s.id} onClick={()=>{selectServer(s.id);}} className={`w-full rounded-lg p-3 flex items-center gap-3 text-left ${selectedId===s.id?'bg-[#35383f]':'hover:bg-[#292c31]'}`}>
              <ServerIcon size={18}/><span className="min-w-0 flex-1"><span className="block font-medium truncate">{s.name}</span><span className="muted text-[11px]">{s.game_version} / {s.loader}</span></span>
              <span className={`w-2 h-2 rounded-full ${online[s.id]?'bg-[#a7bca9]':'bg-[#6f757e]'}`}/></button>)}
          </div>
          {selected&&<div className="min-w-0">
            {exitReports[selected.id]?.unexpected&&<div role="alert" className="mb-4 rounded-lg border border-[#855447] bg-[#352624] p-4 text-[12px] text-[#f1d0c4]">
              <div className="flex items-start justify-between gap-3"><div className="font-semibold flex gap-2 items-center"><AlertTriangle size={16}/>{t('crashTitle')}</div>
                <button className="btn btn-quiet !p-1" disabled={busy} onClick={()=>void guarded(async()=>{
                  await call('clear_server_exit_report',{id:selected.id});setExitReports(old=>{const copy={...old};delete copy[selected.id];return copy;});
                })}>{t('crashDismiss')}</button></div>
              <p className="mt-2">{t(({
                memory:'crashReasonMemory',port:'crashReasonPort',java:'crashReasonJava',permission:'crashReasonPermission',unknown:'crashReasonUnknown'
              } as const)[exitReports[selected.id].reason]||'crashReasonUnknown')}</p>
              <p className="muted mt-2">{t('crashExitCode')}: {exitReports[selected.id].exit_code??'—'} · PID {exitReports[selected.id].pid} · {new Date(exitReports[selected.id].timestamp_ms).toLocaleString(language==='tr'?'tr-TR':'en-GB')}</p>
              <p className="muted mt-1">{t('crashHistoryNote')}</p>
            </div>}
            <div className="panel p-4 mb-4">
              <div className="flex flex-wrap justify-between items-start gap-3"><div><h3 className="font-semibold text-[14px] flex items-center gap-2"><Code2 size={16}/>{t('javaCheckTitle')}</h3>
                <p className="muted text-[11px] mt-1">{t('javaCheckLead')}</p></div>
                <button className="btn" disabled={javaCheckLoading||!selected.java_path} onClick={()=>setJavaCheckNonce(n=>n+1)}><RefreshCw size={14}/>{t('javaCheckRefresh')}</button></div>
              {!selected.java_path?<p role="status" className="text-[#edb8a4] mt-3 text-[12px]">{t('javaSelectionRequired')}</p>:
               javaCheckLoading?<p className="muted mt-3 text-[12px]">{t('javaCheckLoading')}</p>:
               javaCheckError?<p role="alert" className="text-[#f1b1a7] text-[12px] mt-3">{javaCheckError}</p>:
               javaCheck&&<div className="mt-3 text-[12px] space-y-1">
                 <div className={javaCheck.status==='compatible'?'text-[#b5d5b5]':'text-[#edb8a4]'}>
                   {t(javaCheck.status==='compatible'?'javaCheckOK':javaCheck.status==='missing'?'javaCheckMissing':javaCheck.status==='too_old'?'javaCheckOld':'javaCheckUnknown')}
                 </div><p>{t('javaRequired')}: {javaCheck.required_major??'—'} · {t('javaFound')}: {javaCheck.found_major??'—'}</p>
                 <p className="muted break-all">{javaCheck.java_path}</p>
                 <p className="muted">{t('javaRequirementSource')}: {t(javaCheck.source==='mojang'?'javaSourceMojang':javaCheck.source==='cached'?'javaSourceCached':javaCheck.source==='historical'?'javaSourceHistorical':javaCheck.source==='velocity'?'javaSourceVelocity':'javaCheckUnknown')}</p>
                 <p className="muted mt-1">{t('javaLoaderNote')}</p>
                 {javaCheck.detail&&<p className="text-[#edb8a4] break-words">{explainError(javaCheck.detail,language).nextStep}</p>}
               </div>}
              <div className="mt-3 pt-3 border-t border-line space-y-2">
                <label className="label">{t('javaChangePath')}</label>
                <input className="field" value={javaPathEdit} disabled={busy||online[selected.id]} onChange={e=>setJavaPathEdit(e.target.value)} />
                {javaList.length>0&&<select className="field" value="" aria-label={t('detectedJava')} disabled={busy||online[selected.id]}
                  onChange={e=>setJavaPathEdit(e.target.value)}>
                  <option value="">{t('detectedJava')}</option>
                  {javaList.map(item=><option key={item.path} value={item.path}>Java {item.major} — {item.path}</option>)}
                </select>}
                {online[selected.id]&&<p className="muted text-[11px]">{t('javaChangeStopped')}</p>}
                <button className="btn" disabled={busy||online[selected.id]||!javaPathEdit.trim()||javaPathEdit.trim()===selected.java_path}
                  onClick={()=>void guarded(async()=>{
                    await call('update_server_java_path',{id:selected.id,javaPath:javaPathEdit});
                    await refreshServers();setJavaCheckNonce(value=>value+1);
                  },t('saved'))}>{t('javaChangeSave')}</button>
              </div>
            </div><div className="panel p-5 mb-4"><div className="flex flex-wrap gap-3 justify-between items-center"><div><div className="flex gap-3 items-center"><h2 className="text-xl font-semibold">{selected.name}</h2><span className="pill">{online[selected.id]?t('started'):t('stopped')}</span></div>
            <p className="text-[12px] muted mt-2">{selected.game_version} · {selected.loader} {selected.loader_version} · {selected.memory_mb} MB</p></div>
            <div className="flex gap-2 flex-wrap"><button className="btn" title={t('openFolder')} onClick={()=>void guarded(async()=>{await call('open_server_folder',{id:selected.id});})}><FolderOpen size={16}/></button>
              {online[selected.id]?<><button className="btn" disabled={busy||restartViews.some(job=>job.id===selected.id)} onClick={()=>void runServer('restart')}><RotateCcw size={15}/>{t('restart')}</button><button className="btn" disabled={busy||restartViews.some(job=>job.id===selected.id)} onClick={()=>void runServer('stop')}><Square size={15}/>{t('stop')}</button></>:
              <button className="btn btn-primary" disabled={busy||!selected.java_path||restartViews.some(job=>job.id===selected.id)} onClick={()=>void runServer('start')}><Play size={15}/>{t('start')}</button>}
              <button className="btn" disabled={busy} onClick={()=>{setBackupTargetId(selected.id);setPage('backups');}} title={t('backupNow')}><DatabaseBackup size={16}/></button>
              {selected.loader!=='velocity'&&<button className="btn" disabled={busy} onClick={()=>{setPlayitTargetId(selected.id);setPage('playit');}} title={t('playitNav')}><RadioTower size={16}/></button>}
              <button className="btn" disabled={busy||online[selected.id]||restartViews.some(job=>job.id===selected.id)} onClick={()=>{setDeleteChoice('entry');setConfirmName('');setConfirmPath('');setPermanentUnderstand(false);}} title={t('deleteServer')}><Trash2 size={16}/></button>
            </div></div></div>
            <section className="panel overflow-hidden"><div className="flex gap-1 border-b border-line px-4 pt-2 overflow-x-auto">{([{id:'console',key:'console',icon:Terminal},{id:'performance',key:'performance',icon:Activity},{id:'files',key:'filesTab',icon:FolderOpen},...(selected.loader==='velocity'?([{id:'proxy',key:'velocityBackendsTitle',icon:Settings2},{id:'config',key:'config',icon:Settings2}] as const):([{id:'players',key:'playersTab',icon:Users},{id:'config',key:'config',icon:Settings2},{id:'mods',key:'installedMods',icon:Layers3},...(isPluginServer(selected)?[{id:'plugins',key:'plugins',icon:Puzzle}] as const:[])] as const))] as const).map(item=><button key={item.id} onClick={()=>{if(mayLeaveFiles())setServerTab(item.id);}} className={`py-3 px-4 flex gap-2 items-center text-[12px] font-semibold border-b-2 ${serverTab===item.id?'border-[#dadde1] text-white':'border-transparent text-[#989fa7]'}`}>
              <item.icon size={15}/>{t(item.key)}</button>)}</div>
              {serverTab==='proxy'&&selected.loader==='velocity'&&<div className="p-6 space-y-5">
                <div className="flex items-center justify-between gap-3"><div><h3 className="font-semibold">{t('velocityBackendsTitle')}</h3><p className="muted text-[12px] mt-1">{t('velocityBackendsLead')}</p></div>
                  <button className="btn btn-quiet" onClick={()=>void refreshVelocityConfig()}><RefreshCw size={15}/>{t('refresh')}</button></div>
                {velocityError&&<p role="alert" className="text-[#e7a99b] text-[12px]">{velocityError}</p>}
                {velocityConfig&&!velocityConfig.initialized?<div className="border border-line p-4 rounded-lg text-[12px] space-y-2">
                  <p className="font-semibold">{t('velocityFirstLaunch')}</p><p className="muted">{t('velocityFirstLaunchHelp')}</p></div>:velocityConfig&&<>
                  <div className="grid sm:grid-cols-2 gap-3 text-[12px]"><div className="border border-line rounded-lg p-3"><span className="muted">{t('velocityBind')}</span><p>{velocityConfig.bind||'—'}</p></div>
                    <div className="border border-line rounded-lg p-3"><span className="muted">{t('velocityForwardMode')}</span><p>{velocityConfig.forwarding_mode||'—'}</p></div></div>
                  {velocityBackends.map((backend,index)=><div key={index} className="flex flex-wrap gap-2 items-center border border-line rounded-lg p-3">
                    <input className="field flex-1 min-w-[125px]" aria-label={`${t('velocityBackendName')} ${index+1}`} placeholder="lobby" value={backend.name}
                      disabled={busy||online[selected.id]} onChange={e=>{const newName=e.target.value;setVelocityBackends(current=>current.map((b,i)=>i===index?{...b,name:newName}:b));setVelocityTry(current=>current.map(n=>n===backend.name?newName:n));}}/>
                    <input className="field flex-[2] min-w-[175px]" aria-label={`${t('velocityBackendAddress')} ${index+1}`} placeholder="127.0.0.1:25566" value={backend.address}
                      disabled={busy||online[selected.id]} onChange={e=>setVelocityBackends(current=>current.map((b,i)=>i===index?{...b,address:e.target.value}:b))}/>
                    <button className="btn btn-quiet" title={t('velocityRemoveBackend')} disabled={busy||online[selected.id]} onClick={()=>{
                      setVelocityBackends(current=>current.filter((_,i)=>i!==index));setVelocityTry(current=>current.filter(v=>v!==backend.name));
                    }}><Trash2 size={15}/></button>
                  </div>)}
                  <button className="btn" disabled={busy||online[selected.id]||velocityBackends.length>=32} onClick={()=>setVelocityBackends(old=>[...old,{name:'',address:''}])}><Plus size={15}/>{t('velocityAddBackend')}</button>
                  <div><h4 className="font-semibold text-[13px] mb-2">{t('velocityTryOrder')}</h4>
                    <p className="muted text-[12px] mb-3">{t('velocityTryHelp')}</p>
                    {velocityBackends.filter(b=>b.name.trim()).map(backend=>{
                      const index=velocityTry.indexOf(backend.name);return <div key={backend.name} className="flex justify-between items-center border-t border-line py-2 gap-3">
                        <label className="flex items-center gap-2 text-[12px]"><input type="checkbox" checked={index>=0} disabled={busy||online[selected.id]}
                          onChange={e=>setVelocityTry(current=>e.target.checked?[...current,backend.name]:current.filter(n=>n!==backend.name))}/>{backend.name}</label>
                        {index>=0&&<div className="flex gap-1"><button className="btn btn-quiet !p-2" title={t('velocityMoveUp')} disabled={busy||online[selected.id]||index===0}
                          onClick={()=>setVelocityTry(current=>{const arr=[...current];[arr[index-1],arr[index]]=[arr[index],arr[index-1]];return arr;})}><ChevronUp size={14}/></button></div>}
                      </div>;
                    })}
                  </div>
                  <button className="btn btn-primary" disabled={busy||online[selected.id]||!velocityBackends.length||!velocityTry.length}
                    onClick={()=>void saveVelocityConfig()}><Save size={15}/>{t('saveChanges')}</button>
                </>}
                <div className="border border-[#685c45] rounded-lg p-4 text-[12px] space-y-2">
                  <p className="font-semibold">{t('velocitySecurityTitle')}</p><p className="muted leading-5">{t('velocitySecurityHint')}</p>
                  <button className="underline underline-offset-4" onClick={()=>void openUrl('https://docs.papermc.io/velocity/player-information-forwarding/').catch(e=>notify(errorText(e)))}>{t('velocitySecurityDocs')} <ExternalLink size={12} className="inline"/></button>
                </div>
              </div>}
              {serverTab==='console'&&<>
                <div className="p-3 flex flex-wrap gap-2 items-center border-b border-line">
                  <label className="min-w-0 flex-1 relative"><Search size={14} className="absolute top-1/2 -translate-y-1/2 left-3 text-[#929aa4]"/>
                    <input className="field w-full !pl-9" aria-label={t('consoleSearch')} placeholder={t('consoleSearch')} value={consoleSearch} onChange={e=>setConsoleSearch(e.target.value)}/>
                  </label>
                  <label className="relative flex items-center gap-1"><Filter size={14} className="text-[#a6acb5]"/>
                    <select className="field" aria-label={t('consoleAll')} value={consoleFilter} onChange={e=>setConsoleFilter(e.target.value as ConsoleFilter)}>
                      <option value="all">{t('consoleAll')}</option><option value="issues">{t('consoleErrors')}</option>
                      <option value="stdout">{t('consoleStdout')}</option><option value="stderr">{t('consoleStderr')}</option>
                    </select>
                  </label>
                  <label className="text-[12px] flex items-center gap-2 whitespace-nowrap cursor-pointer"><input type="checkbox" checked={consoleAutoScroll} onChange={e=>setConsoleAutoScroll(e.target.checked)}/>{t('consoleAutoScroll')}</label>
                  <button type="button" className="btn btn-quiet" title={t('consoleCopy')} disabled={visibleConsoleLines.length===0}
                    onClick={()=>void copyConsoleLogs()}><Copy size={14}/>{t('consoleCopy')}</button>
                  <button type="button" className="btn btn-quiet" title={t('consoleClear')} disabled={busy||currentConsoleLines.length===0}
                    onClick={()=>void guarded(async()=>{await call('clear_console_history',{id:selected.id});setConsoleLines(prev=>({...prev,[selected.id]:[]}));})}><Eraser size={14}/>{t('consoleClear')}</button>
                </div>
                <p className="muted px-5 py-2 text-[11px]">{t('logsSharingPrivacy')}</p>
                <div ref={consoleViewport}
                  className="bg-[#111315] p-5 font-mono text-[12px] h-[360px] overflow-y-auto" aria-label="Server console" role="log" aria-live="off">
                  <div className="text-[#6f7b87] mb-3">MOBS CONSOLE / {selected.name}</div>
                  {visibleConsoleLines.length?visibleConsoleLines.map(line=><div key={line.sequence} className={`flex gap-3 whitespace-pre-wrap break-all leading-6 ${line.stream==='stderr'?'text-[#dfa69f]':line.stream==='system'?'text-[#a4b4d0]':/\b(warn|error|failed|exception)\b/i.test(line.line)?'text-[#e7cb9c]':'text-[#b6c2b8]'}`}>
                    <span className="text-[#666e78] shrink-0 select-none">{new Date(line.timestamp_ms).toLocaleTimeString(language==='tr'?'tr-TR':'en-GB',{hour12:false})}</span>
                    <span>{line.line}</span>
                  </div>):<p className="text-[#707983]">{online[selected.id]?t('consoleWaiting'):t('consoleStopped')}</p>}
                </div>
                <div className="flex flex-wrap justify-between gap-2 px-3 py-2 text-[11px] muted border-t border-line">
                  <span>{visibleConsoleLines.length} / {currentConsoleLines.length} {t('consoleHistoryCount')}</span>
                  <span>{t('consoleTip')}</span>
                </div>
                <form onSubmit={e=>{e.preventDefault();const command=consoleInput.trim();if(!command)return;void guarded(async()=>{
                  await call('send_command',{id:selected.id,command});
                  setCommandHistory(prev=>({...prev,[selected.id]:[...(prev[selected.id]||[]),command].slice(-30)}));
                  setHistoryCursor(null);setConsoleInput('');
                });}} className="p-3 flex gap-2 border-t border-line">
                  <input className="field flex-1" placeholder={t('commandPlaceholder')} value={consoleInput} onChange={e=>{setConsoleInput(e.target.value);setHistoryCursor(null);}}
                    onKeyDown={e=>{const history=commandHistory[selected.id]||[];
                      if(e.key==='ArrowUp' && history.length){e.preventDefault();const cursor=Math.min(historyCursor===null?0:historyCursor+1,history.length-1);setHistoryCursor(cursor);setConsoleInput(history[history.length-1-cursor]);}
                      if(e.key==='ArrowDown' && historyCursor!==null){e.preventDefault();const cursor=historyCursor-1;setHistoryCursor(cursor<0?null:cursor);setConsoleInput(cursor<0?'':history[history.length-1-cursor]);}
                    }} disabled={!online[selected.id]}/>
                  <button className="btn" disabled={!online[selected.id]||busy||!consoleInput.trim()}><Send size={15}/>{t('send')}</button>
                </form>
              </>}
              {serverTab==='performance'&&<div className="p-5 space-y-5">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div><h3 className="text-[16px] font-semibold">{t('performanceTitle')}</h3>
                    <p className="muted text-[12px] mt-1">{t('performanceLead')}</p></div>
                  <span className="text-[11px] flex items-center gap-2 text-[#a4adb7]"><RefreshCw size={13}/>{t('metricsAutoRefresh')}</span>
                </div>
                {metricsError?<div role="alert" className="border border-[#78534f] rounded-md px-4 py-3 text-[#e5aaa2] text-[12px]">{metricsError}</div>:null}
                {!serverMetrics?.running?<div className="border border-[#394048] rounded-lg bg-[#1a1e22] px-5 py-8 text-center text-[13px] muted">
                  {serverMetrics?t('metricsStopped'):t('metricsLoading')}</div>:<>
                  <div className="grid grid-cols-2 lg:grid-cols-4 gap-3">
                    {([{key:'metricsCpu',value:serverMetrics.cpu_percent===null?t('metricsWarmup'):`${serverMetrics.cpu_percent.toFixed(1)}%`,hint:t('metricsCpuHint')},
                    {key:'metricsRam',value:serverMetrics.memory_bytes===null?'—':`${(serverMetrics.memory_bytes/1048576).toFixed(1)} MiB`,hint:t('metricsRamHint')},
                    {key:'metricsUptime',value:serverMetrics.uptime_seconds===null?'—':formatUptime(serverMetrics.uptime_seconds),hint:t('metricsUptimeHint')},
                    {key:'metricsPid',value:String(serverMetrics.pid??'—'),hint:t('metricsPidHint')} ] as const).map(item=><div key={item.key} className="bg-[#1c2025] border border-[#343a40] p-4 rounded-lg min-w-0">
                      <div className="text-[11px] muted mb-3">{t(item.key)}</div>
                      <div className="text-[22px] font-semibold tracking-tight truncate" title={item.value}>{item.value}</div>
                      <div className="text-[11px] text-[#87909c] mt-2">{item.hint}</div>
                    </div>)}
                  </div>
                  <div className="grid xl:grid-cols-2 gap-4">
                    <MetricTrend title={t('metricsCpuChart')} points={metricSamples} kind="cpu" color="#93b6db"/>
                    <MetricTrend title={t('metricsRamChart')} points={metricSamples} kind="memoryMiB" color="#a4c8ab"/>
                  </div>
                  <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] muted">
                    <span>{t('metricsNotes')}</span>
                    <span>{t('metricsLastSample')}: {new Date(serverMetrics.sampled_at_ms).toLocaleTimeString(language==='tr'?'tr-TR':'en-GB')}</span>
                  </div>
                </>}
              </div>}
              {serverTab==='files'&&<ServerFileManager key={selected.id} serverId={selected.id} running={Boolean(online[selected.id])} disabled={busy} t={t} onDirtyChange={setFileDirty}/>}
              {serverTab==='players'&&selected.loader!=='velocity'&&<ServerPlayerManager key={selected.id} serverId={selected.id} running={Boolean(online[selected.id])} disabled={busy} t={t}/>}
              {serverTab==='config'&&<div className="p-6">
                <div className="border border-line rounded-lg p-4 mb-6 space-y-3">
                  <h3 className="text-[14px] font-semibold">{t('launchArgsTitle')}</h3>
                  <p className="muted text-[12px] leading-5">{t('launchArgsNote')}</p>
                  {launchArgsError&&<p className="text-[#e7a99b] text-[12px]" role="alert">{launchArgsError}</p>}
                  <div>
                    <label className="label" htmlFor="mobs-launch-jvm">{t('launchArgsJvm')}</label>
                    <textarea id="mobs-launch-jvm" className="field w-full font-mono text-[12px] min-h-[76px]" rows={2}
                      spellCheck={false} placeholder="-XX:+UseG1GC -Dfile.encoding=UTF-8"
                      disabled={busy||online[selected.id]||launchArgsSaved?.server_id!==selected.id}
                      value={launchArgsDraft.jvm_args} onChange={e=>setLaunchArgsDraft(p=>({...p,jvm_args:e.target.value}))}/>
                    <p className="muted text-[11px] mt-1">{t('launchArgsJvmExample')}</p>
                  </div>
                  <div>
                    <label className="label" htmlFor="mobs-launch-server">{t('launchArgsServer')}</label>
                    <textarea id="mobs-launch-server" className="field w-full font-mono text-[12px] min-h-[76px]" rows={2}
                      spellCheck={false} placeholder="--example=option"
                      disabled={busy||online[selected.id]||launchArgsSaved?.server_id!==selected.id}
                      value={launchArgsDraft.server_args} onChange={e=>setLaunchArgsDraft(p=>({...p,server_args:e.target.value}))}/>
                    <p className="muted text-[11px] mt-1">{t('launchArgsServerExample')}</p>
                  </div>
                  {online[selected.id]&&<p className="muted text-[12px]">{t('launchArgsStopped')}</p>}
                  <button className="btn btn-primary" disabled={busy||online[selected.id]||launchArgsSaved?.server_id!==selected.id||
                    (launchArgsSaved?.jvm_args===launchArgsDraft.jvm_args&&launchArgsSaved?.server_args===launchArgsDraft.server_args)}
                    onClick={()=>void guarded(async()=>{
                      const value=await call<ServerLaunchArguments>('set_server_launch_arguments',{
                        serverId:selected.id,jvmArgs:launchArgsDraft.jvm_args,serverArgs:launchArgsDraft.server_args,
                      });
                      setLaunchArgsSaved(value);setLaunchArgsDraft({jvm_args:value.jvm_args,server_args:value.server_args});
                      setLaunchArgsError('');
                    },t('saved'))}><Save size={14}/>{t('launchArgsSave')}</button>
                </div>
                <div className="border border-line rounded-lg p-4 mb-6 space-y-2">
                  <label className="flex items-center gap-3 text-[13px] font-semibold">
                    <input type="checkbox" checked={serverAutostartPolicy?.server_id===selected.id && Boolean(serverAutostartPolicy?.auto_start)}
                      disabled={busy||serverAutostartPolicy?.server_id!==selected.id}
                      onChange={e=>{const enabled=e.target.checked;void guarded(async()=>{
                        const policy=await call<{server_id:string;auto_start:boolean}>('set_server_autostart',{serverId:selected.id,autoStart:enabled});
                        setServerAutostartPolicy(current=>current?.server_id===policy.server_id?policy:current);
                      },t('saved'));}}/>
                    {t('serverAutostartLabel')}
                  </label>
                  <p className="muted text-[12px]">{t('serverAutostartHelp')}</p>
                </div>
                {selected.loader!=='velocity'&&<><p className="text-[12px] muted mb-5">{t('configHint')}</p>
                {detailsView.props.status==='loading'&&<p role="status" className="muted text-[12px]">{t('serverDetailsLoading')}</p>}
                {detailsView.props.status==='error'&&<div role="alert" className="text-[12px] text-[#e0b5a8] space-y-2">
                  <p>{t('serverDetailsLoadFailed')}: {detailsView.props.error}</p><button className="btn" disabled={busy} onClick={()=>void details.retryProps(detailsView.scope,detailsView.props)}>{t('serverDetailsRetry')}</button>
                </div>}
                {propValues&&<div className="grid grid-cols-2 gap-5">{PROPS.map(item=><div key={item.key} className={item.key==='motd'||item.key==='online-mode'?'col-span-2':''}>
                  <label className="label">{t(item.label)}</label>
                  {item.key==='online-mode'?<input className="field opacity-70" readOnly value={propValues['online-mode']==='false'?t('off'):t('on')}/>:
                    item.type==='boolean'||item.type==='select'?<select className="field" value={propValues[item.key]||''} disabled={busy||detailsView.props.status!=='ready'} onChange={e=>details.edit(detailsView.scope,item.key,e.target.value)}>
                    {(item.type==='boolean'?['true','false']:item.options||[]).map(v=><option key={v} value={v}>{v==='true'?t('on'):v==='false'?t('off'):v}</option>)}</select>:
                    <input className="field" type={item.type} value={propValues[item.key]||''} disabled={busy||detailsView.props.status!=='ready'} onChange={e=>details.edit(detailsView.scope,item.key,e.target.value)}/>}
                </div>)}</div>}
                <p className="text-[12px] text-[#c6b2a4] mt-5">{t('onlineWarning')}</p>
                <button className="btn btn-primary mt-6" disabled={busy||detailsView.props.status!=='ready'} onClick={()=>void saveProps()}><Check size={16}/>{t('saveChanges')}</button></>}
              </div>}
              {serverTab==='plugins'&&isPluginServer(selected)&&<div className="p-5">
                <div className="flex flex-wrap justify-between items-center gap-2 mb-4"><h3 className="font-semibold">{t('pluginInstalled')}</h3>
                  <button className="btn btn-quiet" onClick={()=>{if(details.getSnapshot().scope===detailsView.scope&&plugins.selectTarget(selected.id,true)){setPluginInstalledTab('installed');setPage('plugins');}}}>{t('pluginOpen')} <ArrowRight size={15}/></button></div>
                {!detailPluginList||detailPluginList.status==='loading'?<p role="status" className="muted text-[12px]">{t('serverDetailsLoading')}</p>:
                  detailPluginList.status==='error'?<div role="alert" className="text-[12px] text-[#e0b5a8] space-y-2"><p>{t('serverDetailsLoadFailed')}: {detailPluginList.error}</p><button className="btn" disabled={busy} onClick={()=>void plugins.refreshDetail(detailsView.scope,detailPluginList)}>{t('serverDetailsRetry')}</button></div>:
                  detailPluginList.status==='ready'&&(detailPluginList.value.length?detailPluginList.value.map(plugin=><div key={plugin.filename} className="flex items-center justify-between gap-3 border-t border-line py-3 text-[12px]"><span className="break-all">{plugin.filename}</span><span className="muted">{plugin.enabled?t('pluginEnabled'):t('pluginDisabled')}</span></div>):<p className="muted text-[12px]">{t('pluginNone')}</p>)}
              </div>}
              {serverTab==='mods'&&selected.loader!=='velocity'&&<div className="p-5"><div className="flex justify-between items-center mb-4"><h3 className="font-semibold">{t('installedMods')}</h3><button className="btn btn-quiet" onClick={()=>setPage('mods')}>{t('openMods')} <ArrowRight size={15}/></button></div>
                {detailsView.mods.status==='loading'?<p role="status" className="muted text-[12px]">{t('serverDetailsLoading')}</p>:
                  detailsView.mods.status==='error'?<div role="alert" className="text-[12px] text-[#e0b5a8] space-y-2"><p>{t('serverDetailsLoadFailed')}: {detailsView.mods.error}</p><button className="btn" disabled={busy} onClick={()=>void details.retryMods(detailsView.scope,detailsView.mods)}>{t('serverDetailsRetry')}</button></div>:
                  detailsView.mods.status==='ready'&& (installed.length?installed.map(file=><div key={file} className="flex justify-between gap-3 items-center border-t border-line py-3"><span className="text-[12px] break-all">{file}</span><button className="btn btn-quiet" disabled={busy||online[selected.id]} title={t('removeMod')} onClick={()=>void removeMod(file)}><Trash2 size={15}/></button></div>):
                  <p className="muted text-[12px]">{t('noInstalled')}</p>)}</div>}
            </section>
          </div>}</div>}
          {archives.length>0&&<section className="panel p-5 mt-5">
            <div className="flex items-center gap-2 mb-3"><Archive size={18}/><h3 className="font-semibold">{t('archivedServers')}</h3></div>
            <p className="muted text-[12px] mb-4">{t('archiveHint')}</p>
            {archives.map(item=><div key={item.id} className="py-3 border-t border-line flex items-center justify-between gap-4">
              <div className="min-w-0"><div className="text-[13px] font-semibold">{item.name}</div>
                <div className="muted text-[11px] break-all">{item.original_path}</div>
                <div className="muted text-[11px]">{item.archived_at}</div></div>
              <button className="btn shrink-0" disabled={busy} onClick={()=>void restoreServer(item)}><RotateCcw size={15}/>{t('restoreArchive')}</button>
            </div>)}
          </section>}
        </>}

        {page==='mods'&&<>
          <ShellTitle title={t('browseMods')} description={t('modsLead')}/>
          <section className="panel p-5 mb-5">
            <div className="flex flex-wrap items-center gap-2 mb-5">
              <button className={`btn ${filters.environment===null?'btn-primary':''}`} onClick={()=>updateFilter('environment',null)}>{t('browseAll')}</button>
              <button className={`btn ${filters.environment==='server_only'?'btn-primary':''}`} onClick={()=>updateFilter('environment','server_only')}>{t('serverOnly')}</button>
              <button className={`btn ${filters.environment==='client_and_server'?'btn-primary':''}`} onClick={()=>updateFilter('environment','client_and_server')}>{t('bothSides')}</button>
              <button className="btn btn-quiet ml-auto" onClick={resetModFilters}><X size={14}/>{t('resetFilters')}</button>
            </div>
            <div className="relative mb-4"><Search size={18} className="absolute left-3 top-3 text-[#9299a2]"/><input className="field pl-10" value={filters.query} onChange={e=>updateFilter('query',e.target.value)} placeholder={t('searchPlaceholder')} aria-label={t('searchPlaceholder')}/></div>
            <div className="grid grid-cols-2 xl:grid-cols-5 gap-3">
              <div><label className="label">{t('versionFilter')}</label><select className="field" value={filters.game_version||''} onChange={e=>updateFilter('game_version',e.target.value||null)}><option value="">{t('anyVersion')}</option>{versions?.versions.map(v=><option key={v.id} value={v.id}>{v.id}{v.type==='snapshot'?' *':''}</option>)}</select></div>
              <div><label className="label">{t('loader')}</label><select className="field" value={filters.loader||''} onChange={e=>updateFilter('loader',e.target.value||null)}><option value="">{t('anyLoader')}</option><option value="fabric">Fabric</option><option value="forge">Forge</option><option value="neoforge">NeoForge</option><option value="quilt">Quilt</option></select></div>
              <div><label className="label">{t('category')}</label><select className="field" value={filters.category||''} onChange={e=>updateFilter('category',e.target.value||null)}><option value="">{t('anyCategory')}</option>{CATEGORIES.map(s=><option key={s} value={s}>{s.replaceAll('-',' ')}</option>)}</select></div>
              <div><label className="label">{t('environment')}</label><select className="field" value={filters.environment||''} onChange={e=>updateFilter('environment',e.target.value||null)}><option value="">{t('anySide')}</option><option value="server_only">{t('serverOnly')}</option><option value="client_and_server">{t('bothSides')}</option><option value="dedicated_server_only">Dedicated server</option><option value="client_or_server">Client or server</option><option value="client_only">{t('clientOnly')}</option><option value="dedicated_server_only">Dedicated server</option><option value="client_or_server">Client or server</option><option value="server_only_client_optional">{t('serverClientOptional')}</option><option value="client_only_server_optional">{t('clientServerOptional')}</option><option value="unknown">{t('unknownSide')}</option></select></div>
              <div><label className="label">{t('sort')}</label><select className="field" value={filters.sort} onChange={e=>updateFilter('sort',e.target.value)}><option value="downloads">{t('sortDownloads')}</option><option value="relevance">{t('sortRelevance')}</option><option value="follows">{t('sortFollows')}</option><option value="newest">{t('sortNewest')}</option><option value="updated">{t('sortUpdated')}</option></select></div>
            </div>
            <div className="flex flex-wrap gap-3 items-end mt-4"><div className="min-w-[240px]"><label className="label">{t('targetServer')}</label><select className="field" value={modTargetId} onChange={e=>{setModTargetId(e.target.value);setModPlan(null);}}>
              <option value="">{t('noTarget')}</option>{servers.filter(isModdedServer).map(s=><option key={s.id} value={s.id}>{s.name} · {s.game_version}/{s.loader}</option>)}</select></div>
              <button className="btn" disabled={!modTarget} onClick={matchTargetVersion}><Check size={15}/>{t('matchServer')}</button>
              <button className="btn" onClick={()=>setSearchNonce(n=>n+1)}><RefreshCw size={15}/>{t('refresh')}</button></div>
            <p className="muted text-[12px] mt-3">{t('filterHint')}</p>
            {!canInstall&&<p className="text-[#c7b29e] text-[12px] mt-1">{t('installUnavailable')}</p>}
          </section>
          {chosenMod?<><button className="btn btn-quiet mb-4" onClick={()=>setChosenMod(null)}><ArrowLeft size={16}/>{t('backResults')}</button>
            <div className="panel p-6"><div className="flex gap-4 items-center mb-5">{chosenMod.icon_url&&<img src={chosenMod.icon_url} alt="" loading="lazy" className="w-14 h-14 rounded-lg object-cover"/>}<div><h2 className="section-title">{chosenMod.title}</h2><p className="muted text-[12px] mt-1">{chosenMod.description}</p></div></div>
              <div className="eyebrow mb-2">{t('modVersions')}</div>
              {modVersionsLoading?<p className="muted py-5">{t('exploring')}</p>:modVersions.length?modVersions.map(v=><div key={v.id} className="border-t border-line py-4 flex justify-between items-center gap-4"><div className="min-w-0"><div className="font-semibold">{v.version_number} <span className="muted text-[11px]">{v.version_type||''}</span></div>
                <p className="muted text-[11px] mt-1 break-words">{v.loaders.join(' / ')} · {v.game_versions.slice(0,6).join(', ')}{v.game_versions.length>6?' …':''} · {v.dependencies.filter(d=>d.dependency_type==='required').length} {t('dependencies')}</p></div>
                <button className="btn" disabled={!canInstall||busy||!modTarget||!v.game_versions.includes(modTarget.game_version)||!v.loaders.includes(modTarget.loader)||Boolean(modTarget&&online[modTarget.id])} onClick={()=>void reviewMod(v)}><ShieldAlert size={15}/>{t('chooseInstall')}</button></div>):<p className="muted py-4">{t('incompatible')}</p>}
            </div></>:
            <><div className="flex justify-between items-center mb-3"><h2 className="section-title">{filters.query?t('results'):t('recommended')}</h2><span className="muted text-[12px]">{fmtNum(searchResults.total_hits)}</span></div>
              {searchLoading?<Empty icon={Search} title={t('exploring')} text={t('browseMods')}/>:
                searchResults.hits.length?<div className="grid grid-cols-1 lg:grid-cols-2 gap-4">{searchResults.hits.map(hit=><button key={hit.project_id} onClick={()=>setChosenMod(hit)} className="panel p-5 text-left flex gap-4 hover:bg-[#292d32] focus-visible:outline">
                  <div className="w-14 h-14 rounded-lg shrink-0 bg-[#30353b] grid place-items-center overflow-hidden">{hit.icon_url?<img src={hit.icon_url} alt="" loading="lazy" className="w-full h-full object-cover"/>:<PackagePlus size={22}/>}</div>
                  <div className="min-w-0 flex-1"><div className="font-semibold">{hit.title}</div><p className="muted text-[12px] mt-1 leading-5 line-clamp-2">{hit.description}</p>
                    <div className="text-[#a7afb9] text-[11px] mt-3 flex flex-wrap gap-3"><span><Download size={12} className="inline"/> {fmtNum(hit.downloads)}</span><span>{hit.categories.filter(c=>!['fabric','forge','neoforge','quilt'].includes(c)).slice(0,2).join(' · ')}</span></div></div>
                    <ArrowRight size={15} className="muted shrink-0 self-center"/></button>)}</div>:
                <Empty icon={Search} title={t('noResults')} text={t('noHits')}/>}
              {searchResults.total_hits>24&&<div className="flex gap-3 items-center justify-center mt-6"><button className="btn" disabled={filters.offset===0} onClick={()=>setFilters(f=>({...f,offset:Math.max(0,f.offset-24)}))}><ArrowLeft size={15}/>{t('previous')}</button>
                <span className="muted text-[12px]">{t('pageLabel')} {filters.offset/24+1}</span>
                <button className="btn" disabled={filters.offset+24>=searchResults.total_hits||filters.offset>=480} onClick={()=>setFilters(f=>({...f,offset:f.offset+24}))}>{t('next')}<ArrowRight size={15}/></button></div>}
            </>}
        </>}

        {page==='plugins'&&<>
          <ShellTitle title={t('pluginTitle')} description={t('pluginLead')}/>
          <div className="flex flex-wrap gap-2 items-center mb-5" role="tablist" aria-label={t('plugins')}>
            <button className={`btn ${pluginInstalledTab==='discover'?'btn-primary':''}`} onClick={()=>setPluginInstalledTab('discover')}><Search size={15}/>{t('pluginDiscover')}</button>
            <button className={`btn ${pluginInstalledTab==='installed'?'btn-primary':''}`} onClick={()=>setPluginInstalledTab('installed')}><Puzzle size={15}/>{t('pluginInstalled')}</button>
          </div>
          <section className="panel p-5 mb-5 space-y-4">
            <div className="flex gap-3 items-end flex-wrap"><div className="flex-1 min-w-[240px]"><label className="label">{t('targetServer')}</label><select className="field" value={pluginTargetId} onChange={event=>{const id=event.target.value;if(!id||serversRef.current.some(s=>s.id===id&&isPluginServer(s)))plugins.selectTarget(id);}}>
              <option value="">{t('noTarget')}</option>{servers.filter(isPluginServer).map(server=><option key={server.id} value={server.id}>{server.name} · {server.game_version}/{server.loader}</option>)}
            </select></div><button className="btn" disabled={!pluginTarget} onClick={matchPluginServer}><Check size={15}/>{t('matchServer')}</button></div>
            <p className="muted text-[12px]">{t('pluginTargetHelp')}</p>
            {pluginTarget&&online[pluginTarget.id]&&<p className="text-[#d7ac9e] text-[12px]">{t('pluginMustStop')}</p>}
            {pluginTarget&&pluginView.list.status==='loading'&&<p role="status" className="muted text-[12px]">{t('serverDetailsLoading')}</p>}
            {pluginTarget&&pluginView.list.status==='error'&&<div role="alert" className="text-[12px] text-[#e0b5a8] space-y-2"><p>{t('serverDetailsLoadFailed')}: {pluginView.list.error}</p><button className="btn" disabled={busy} onClick={()=>void plugins.refreshTarget(pluginView.scope,pluginView.list)}>{t('serverDetailsRetry')}</button></div>}
            {!servers.some(isPluginServer)&&<p className="text-[#d7ac9e] text-[12px]">{t('pluginNeedServer')}</p>}
          </section>
          {pluginInstalledTab==='installed'?<section className="panel p-5 max-w-[1000px]">
            <div className="flex flex-wrap items-center justify-between gap-3 mb-3"><div><h2 className="section-title">{t('pluginInstalled')}</h2><p className="muted text-[12px] mt-1">{t('pluginInstalledHelp')}</p></div>
              <div className="flex flex-wrap gap-2"><button className="btn" disabled={!pluginTarget||pluginUpdatesLoading||busy||pluginView.list.status==='loading'} onClick={()=>pluginTarget&&void guarded(()=>plugins.refreshTarget(pluginView.scope,pluginView.list))}><RefreshCw size={15}/>{t('refresh')}</button>
                <button className="btn" disabled={!pluginListReady||pluginUpdatesLoading||busy} onClick={()=>void checkPluginUpdates()}><RefreshCw size={15}/>{pluginUpdatesLoading?t('exploring'):t('pluginCheckUpdates')}</button></div></div>
            {pluginView.updates.status==='error'&&<p role="alert" className="text-[#e0b5a8] text-[12px] mb-3">{t('serverDetailsLoadFailed')}: {pluginView.updates.error}</p>}
            {pluginTarget?pluginView.list.status==='ready'&&(installedPlugins.length?installedPlugins.map(plugin=>{
              const update=pluginUpdates.find(item=>item.project_id===plugin.project_id&&item.filename===plugin.filename&&item.current_version===plugin.version_number);
              return <div key={plugin.filename} className="border-t border-line py-4 flex gap-3 items-center justify-between flex-wrap">
                <div className="min-w-0 flex-1"><h3 className="font-semibold break-all">{plugin.filename}</h3>
                  <p className="muted text-[11px] mt-1">{plugin.version_number||t('pluginUnmanaged')} · {plugin.enabled?t('pluginEnabled'):t('pluginDisabled')}</p>
                  {update&&<p className="text-[#b9d1bd] text-[12px] mt-1">{t('pluginUpdateFound')}: {update.available_version}</p>}</div>
                <div className="flex flex-wrap gap-2">
                  {update&&<button className="btn" disabled={busy||!pluginListReady||online[pluginTargetId]} onClick={()=>void reviewPluginUpdate(update)}><Download size={15}/>{t('pluginUpdate')}</button>}
                  <button className="btn" disabled={busy||!pluginListReady||online[pluginTargetId]} onClick={()=>void managePlugin(plugin.filename,plugin.enabled?'disable':'enable')}>{plugin.enabled?t('pluginDisable'):t('pluginEnable')}</button>
                  <button className="btn btn-quiet" title={t('pluginRemove')} disabled={busy||!pluginListReady||online[pluginTargetId]} onClick={()=>void managePlugin(plugin.filename,'remove')}><Trash2 size={15}/></button>
                </div>
              </div>;
            }):<Empty icon={Puzzle} title={t('pluginNone')} text={t('pluginInstalledHelp')}/>):<Empty icon={ServerIcon} title={t('pluginNeedServer')} text={t('pluginTargetHelp')}/>}
          </section>:<>
            <section className="panel p-5 mb-5 space-y-4">
              <div className="flex gap-2 flex-wrap items-center"><h2 className="section-title">{t('pluginDiscover')}</h2><button className="btn btn-quiet ml-auto" onClick={()=>{setPluginFilters(initialFilter);setChosenPlugin(null);plugins.clearPlan(pluginView.scope);}}><X size={15}/>{t('resetFilters')}</button></div>
              <div className="relative"><Search size={18} className="absolute left-3 top-3 text-[#9299a2]"/><input className="field pl-10" placeholder={t('pluginSearch')} value={pluginFilters.query} onChange={e=>updatePluginFilter('query',e.target.value)}/></div>
              <div className="grid grid-cols-2 xl:grid-cols-4 gap-3">
                <div><label className="label">{t('versionFilter')}</label><select className="field" value={pluginFilters.game_version||''} onChange={e=>updatePluginFilter('game_version',e.target.value||null)}><option value="">{t('anyVersion')}</option>{versions?.versions.map(v=><option key={v.id} value={v.id}>{v.id}</option>)}</select></div>
                <div><label className="label">{t('pluginPlatform')}</label><select className="field" value={pluginFilters.loader||''} onChange={e=>updatePluginFilter('loader',e.target.value||null)}><option value="">{t('anyLoader')}</option>{['paper','spigot','purpur'].map(loader=><option key={loader} value={loader}>{loader}</option>)}</select></div>
                <div><label className="label">{t('category')}</label><select className="field" value={pluginFilters.category||''} onChange={e=>updatePluginFilter('category',e.target.value||null)}><option value="">{t('anyCategory')}</option>{PLUGIN_CATEGORIES.map(category=><option key={category} value={category}>{category.replaceAll('-',' ')}</option>)}</select></div>
                <div><label className="label">{t('sort')}</label><select className="field" value={pluginFilters.sort} onChange={e=>updatePluginFilter('sort',e.target.value)}><option value="downloads">{t('sortDownloads')}</option><option value="relevance">{t('sortRelevance')}</option><option value="follows">{t('sortFollows')}</option><option value="newest">{t('sortNewest')}</option><option value="updated">{t('sortUpdated')}</option></select></div>
              </div>
              <div className="flex items-center justify-between gap-2 flex-wrap"><p className="muted text-[12px]">{t('pluginExploreWithoutServer')}</p><button className="btn" onClick={()=>setPluginNonce(n=>n+1)}><RefreshCw size={15}/>{t('refresh')}</button></div>
            </section>
            {chosenPlugin?<><button className="btn btn-quiet mb-4" onClick={()=>{setChosenPlugin(null);plugins.clearPlan(pluginView.scope);}}><ArrowLeft size={16}/>{t('backResults')}</button>
              <section className="panel p-6 max-w-[1000px]"><div className="flex gap-4 items-center mb-5"><div className="w-16 h-16 shrink-0 bg-[#30353b] rounded-lg grid place-items-center overflow-hidden">{chosenPlugin.icon_url?<img src={chosenPlugin.icon_url} alt="" loading="lazy" className="w-full h-full object-cover"/>:<Puzzle size={27}/>}</div><div><h2 className="section-title">{chosenPlugin.title}</h2><p className="muted text-[12px] mt-1">{chosenPlugin.description}</p></div></div>
                <h3 className="font-semibold mb-3">{t('pluginVersions')}</h3>{pluginVersionsLoading?<p className="muted py-4">{t('exploring')}</p>:pluginVersions.length?pluginVersions.map(version=><div key={version.id} className="border-t border-line py-4 flex items-center justify-between flex-wrap gap-3">
                  <div className="min-w-0"><p className="font-semibold">{version.version_number} <span className="muted text-[11px]">{version.version_type}</span></p><p className="muted text-[11px] mt-1 break-words">{version.loaders.join(' · ')} · {version.game_versions.slice(0,6).join(', ')} · {version.dependencies.filter(d=>d.dependency_type==='required').length} {t('dependencies')}</p></div>
                  <button className="btn" disabled={busy||!pluginListReady||!pluginTarget||online[pluginTargetId]||!compatiblePlugin(version,pluginTarget)||(Boolean(version.project_id)&&version.project_id!==chosenPlugin.project_id)} onClick={()=>void reviewPlugin(version)}><ShieldAlert size={15}/>{t('chooseInstall')}</button>
                </div>):<p className="muted py-4">{t('incompatible')}</p>}</section>
            </>:<>
              <div className="flex justify-between items-center mb-3"><h2 className="section-title">{pluginFilters.query?t('results'):t('recommended')}</h2><span className="muted text-[12px]">{fmtNum(pluginResults.total_hits)}</span></div>
              {pluginSearchError&&<p role="alert" className="text-[#e3a9a0] text-[12px] mb-3">{pluginSearchError}</p>}
              {pluginSearchLoading?<Empty icon={Search} title={t('exploring')} text={t('pluginDiscover')}/>:pluginResults.hits.length?<div className="grid grid-cols-1 lg:grid-cols-2 gap-4">{pluginResults.hits.map(hit=><button key={hit.project_id} onClick={()=>{setChosenPlugin(hit);plugins.clearPlan(pluginView.scope);}} className="panel p-5 flex gap-4 text-left hover:bg-[#292d32] focus-visible:outline">
                <div className="w-14 h-14 rounded-lg shrink-0 bg-[#30353b] grid place-items-center overflow-hidden">{hit.icon_url?<img src={hit.icon_url} alt="" loading="lazy" className="w-full h-full object-cover"/>:<Puzzle size={22}/>}</div><div className="min-w-0 flex-1"><p className="font-semibold">{hit.title}</p><p className="muted text-[12px] mt-1 leading-5 line-clamp-2">{hit.description}</p><div className="text-[#a7afb9] text-[11px] mt-3 flex gap-3"><span><Download size={12} className="inline"/> {fmtNum(hit.downloads)}</span><span>{hit.categories.filter(c=>!['paper','spigot','bukkit','purpur'].includes(c)).slice(0,2).join(' · ')}</span></div></div><ArrowRight size={15} className="muted shrink-0 self-center"/>
              </button>)}</div>:<Empty icon={Search} title={t('noResults')} text={t('noHits')}/>}
              {pluginResults.total_hits>24&&<div className="flex gap-3 items-center justify-center mt-6"><button className="btn" disabled={pluginFilters.offset===0} onClick={()=>setPluginFilters(f=>({...f,offset:Math.max(0,f.offset-24)}))}><ArrowLeft size={15}/>{t('previous')}</button><span className="muted text-[12px]">{t('pageLabel')} {pluginFilters.offset/24+1}</span><button className="btn" disabled={pluginFilters.offset+24>=pluginResults.total_hits||pluginFilters.offset>=480} onClick={()=>setPluginFilters(f=>({...f,offset:f.offset+24}))}>{t('next')}<ArrowRight size={15}/></button></div>}
            </>}
          </>}
          {pluginTarget&&pluginView.plan.status==='loading'&&<p role="status" className="muted text-[12px] mt-4">{t('serverDetailsLoading')}</p>}
          {pluginTarget&&pluginView.plan.status==='error'&&<p role="alert" className="text-[#e0b5a8] text-[12px] mt-4">{t('serverDetailsLoadFailed')}: {pluginView.plan.error}</p>}
          {pluginTarget&&pluginPlan&&<section className="panel p-5 max-w-[1000px] mt-5 space-y-4" role="region" aria-label={t('pluginReview')}>
            <div className="flex justify-between gap-3 items-start"><div><div className="eyebrow">{t('pluginReview')}</div><h3 className="font-semibold text-lg mt-2">{pluginPlan.filename}</h3><p className="muted text-[12px]">{pluginPlan.version_number} · {pluginPlan.operation==='update'?t('pluginUpdate'):t('pluginInstall')}</p></div><button className="btn btn-quiet" onClick={()=>plugins.clearPlan(pluginView.scope,pluginView.plan)} aria-label={t('back')}><X size={17}/></button></div>
            {pluginPlan.previous_filename&&<p className="muted text-[12px]">{t('pluginPrevious')}: {pluginPlan.previous_filename} · {pluginPlan.previous_version}</p>}
            {pluginPlan.dependencies.length>0&&<div className="border-t border-line pt-3"><h4 className="font-semibold text-[13px]">{t('dependencies')}</h4>{pluginPlan.dependencies.map(dep=><p key={dep} className="muted text-[12px] break-all">{dep}</p>)}</div>}
            {pluginPlan.warnings.map((warning,index)=><p key={index} className="text-[#d7ac9e] text-[12px]">{warning}</p>)}
            <button className="btn btn-primary" disabled={busy||!plugins.canCommit(pluginView.scope,pluginView.list,pluginView.plan)||Boolean(online[pluginPlan.server_id])} onClick={()=>void commitPlugin()}><Download size={15}/>{pluginPlan.operation==='update'?t('pluginUpdate'):t('pluginInstall')}</button>
          </section>}
        </>}

        {page==='modpacks'&&<>
          <ShellTitle title={t('packTitle')} description={t('packLead')}/>
          <section className="panel p-5 mb-5">
            <div className="flex flex-wrap gap-2 mb-5" role="group" aria-label={t('packSource')}>
              <button className={`btn ${packSource==='modrinth'?'btn-primary':''}`} disabled={busy} onClick={()=>{setPackSource('modrinth');setPackPreview(null);setPackOptional([]);}}>{t('packOnline')}</button>
              <button className={`btn ${packSource==='local'?'btn-primary':''}`} disabled={busy} onClick={()=>{setPackSource('local');setPackPreview(null);setPackOptional([]);}}>{t('packLocal')}</button>
            </div>
            {packSource==='modrinth'&&<>
              <div className="flex flex-wrap items-center gap-2 mb-4">
                <button className={`btn ${packFilters.environment===null?'btn-primary':''}`} onClick={()=>updatePackFilter('environment',null)}>{t('browseAll')}</button>
                <button className={`btn ${packFilters.environment==='server_only'?'btn-primary':''}`} onClick={()=>updatePackFilter('environment','server_only')}>{t('serverOnly')}</button>
                <button className={`btn ${packFilters.environment==='client_and_server'?'btn-primary':''}`} onClick={()=>updatePackFilter('environment','client_and_server')}>{t('bothSides')}</button>
                <button className="btn btn-quiet ml-auto" onClick={resetPackFilters}><X size={14}/>{t('resetFilters')}</button>
              </div>
              <div className="relative mb-4"><Search size={18} className="absolute left-3 top-3 text-[#9299a2]"/>
                <input aria-label={t('packSearchHint')} className="field pl-10" maxLength={80} value={packFilters.query} onChange={e=>updatePackFilter('query',e.target.value)} placeholder={t('packSearchHint')}/></div>
              <div className="grid grid-cols-2 xl:grid-cols-5 gap-3">
                <div><label className="label">{t('versionFilter')}</label><select className="field" value={packFilters.game_version||''} onChange={e=>updatePackFilter('game_version',e.target.value||null)}><option value="">{t('anyVersion')}</option>{versions?.versions.map(v=><option key={v.id} value={v.id}>{v.id}{v.type==='snapshot'?' *':''}</option>)}</select></div>
                <div><label className="label">{t('loader')}</label><select className="field" value={packFilters.loader||''} onChange={e=>updatePackFilter('loader',e.target.value||null)}><option value="">{t('anyLoader')}</option><option value="fabric">Fabric</option><option value="forge">Forge</option><option value="neoforge">NeoForge</option><option value="quilt">Quilt</option></select></div>
                <div><label className="label">{t('category')}</label><select className="field" value={packFilters.category||''} onChange={e=>updatePackFilter('category',e.target.value||null)}><option value="">{t('anyCategory')}</option>{PACK_CATEGORIES.map(c=><option key={c} value={c}>{c.replaceAll('-',' ')}</option>)}</select></div>
                <div><label className="label">{t('environment')}</label><select className="field" value={packFilters.environment||''} onChange={e=>updatePackFilter('environment',e.target.value||null)}><option value="">{t('anySide')}</option><option value="server_only">{t('serverOnly')}</option><option value="client_and_server">{t('bothSides')}</option><option value="client_only">{t('clientOnly')}</option><option value="dedicated_server_only">Dedicated server</option><option value="client_or_server">Client or server</option><option value="server_only_client_optional">{t('serverClientOptional')}</option><option value="client_only_server_optional">{t('clientServerOptional')}</option><option value="unknown">{t('unknownSide')}</option></select></div>
                <div><label className="label">{t('sort')}</label><select className="field" value={packFilters.sort} onChange={e=>updatePackFilter('sort',e.target.value)}><option value="downloads">{t('sortDownloads')}</option><option value="relevance">{t('sortRelevance')}</option><option value="follows">{t('sortFollows')}</option><option value="newest">{t('sortNewest')}</option><option value="updated">{t('sortUpdated')}</option></select></div>
              </div>
            </>}
            <div className="flex flex-wrap items-end gap-3 mt-5">
              <div className="min-w-[245px] flex-1 max-w-[450px]"><label className="label" htmlFor="pack-target">{t('packTarget')}</label><select id="pack-target" className="field" disabled={busy} value={packTargetId} onChange={e=>{
                const id=e.target.value;setPackTargetId(id);setPackPreview(null);setPackOptional([]);
                if(packSource==='modrinth'&&packReference)void loadPackVersions(packReference,chosenPack,id);
              }}><option value="">{t('noTarget')}</option>{servers.filter(isModdedServer).map(s=><option key={s.id} value={s.id}>{s.name} · {s.game_version}/{s.loader}</option>)}</select></div>
              {packSource==='modrinth'&&<><button className="btn" disabled={!selectedPackServer} onClick={matchPackTarget}><Check size={15}/>{t('matchServer')}</button>
                <button className="btn" onClick={findModpacks}><RefreshCw size={15}/>{t('refresh')}</button></>}
            </div>
            {packSource==='modrinth'&&<p className="muted text-[12px] mt-3">{t('packBrowseHint')}</p>}
            {selectedPackServer&&online[packTargetId]&&<p className="text-[#d7ac9e] text-[12px] mt-3">{t('packMustStop')}</p>}
            {packSource==='local'&&<div className="border-t border-line pt-5 mt-5 space-y-3">
              <p className="muted text-[12px]">{t('packHelp')}</p>
              <label className="label">{t('packFile')}</label>
              <div className="flex gap-2 flex-wrap sm:flex-nowrap"><input className="field flex-1 min-w-0" disabled={busy} value={packPath} onChange={e=>{setPackPath(e.target.value);setPackPreview(null);setPackOptional([]);}} placeholder="/home/user/Downloads/my-pack.mrpack"/>
                <button className="btn" disabled={busy} onClick={()=>void choosePackFile()}><FolderOpen size={15}/>{t('chooseFile')}</button>
                <button className="btn btn-primary" disabled={!packTargetId||busy||Boolean(online[packTargetId])||!packPath.trim()} onClick={()=>void inspectPack()}><Search size={15}/>{t('inspect')}</button></div>
              {!servers.length&&<p className="muted text-[12px]">{t('packNoServer')}</p>}
            </div>}
          </section>
          {packSource==='modrinth'&&<>
            {(chosenPack||packVersionsLoading||(packReference.trim()&&(packVersions.length>0||packVersionsError)))? <>
              <button className="btn btn-quiet mb-4" onClick={()=>{setChosenPack(null);setPackReference('');setPackVersions([]);setPackVersionId('');setPackPreview(null);}}><ArrowLeft size={16}/>{t('backResults')}</button>
              <section className="panel p-6 mb-5">
                <div className="flex gap-4 items-center mb-5">
                  {chosenPack?.icon_url?<img src={chosenPack.icon_url} alt="" className="w-16 h-16 rounded-xl object-cover" loading="lazy"/>:<div className="w-16 h-16 rounded-xl bg-[#30353b] grid place-items-center"><Archive size={24}/></div>}
                  <div className="min-w-0"><h2 className="section-title">{chosenPack?.title||packReference}</h2><p className="muted text-[12px] mt-1">{chosenPack?.description||t('packBrowseHint')}</p></div>
                </div>
                <h3 className="eyebrow mb-3">{t('packSelectVersion')}</h3>
                {packVersionsLoading?<p className="muted py-5">{t('exploring')}</p>:packVersionsError?<p role="alert" className="text-[#e3a9a0] text-[12px]">{packVersionsError}</p>:packVersions.length?<div className="divide-y divide-line max-h-[420px] overflow-auto">{packVersions.map(v=><div key={v.id} className="py-4 flex gap-4 justify-between items-center">
                  <div className="min-w-0"><p className="text-[13px] font-semibold">{v.version_number} <span className="muted text-[11px]">{v.version_type}</span></p><p className="muted text-[11px] mt-1">{v.loaders.join(' / ')} · {v.game_versions.slice(0,6).join(', ')}{v.game_versions.length>6?' …':''}</p></div>
                  <button className={`btn shrink-0 ${packVersionId===v.id?'btn-primary':''}`} disabled={busy||!packTargetId||v.compatible!==true||Boolean(online[packTargetId])} onClick={()=>{setPackVersionId(v.id);setPackPreview(null);setPackOptional([]);}}>{!packTargetId?t('packNeedTarget'):v.compatible===false?t('incompatible'):packVersionId===v.id?t('packChosen'):t('packChooseVersion')}</button>
                </div>)}</div>:<p className="muted text-[12px] py-5">{t('packNoCompatible')}</p>}
                {packVersions.length>0&&<div className="border-t border-line mt-4 pt-4 flex flex-wrap gap-3 items-center justify-between"><p className="muted text-[12px]">{t('packLoaderNote')}</p>
                  <button className="btn btn-primary" disabled={!packTargetId||busy||Boolean(online[packTargetId])||!packVersionId} onClick={()=>void inspectPack()}><ShieldAlert size={15}/>{t('inspect')}</button></div>}
              </section>
            </>:<>
              <div className="flex flex-wrap justify-between items-center gap-3 mb-4"><h2 className="section-title">{packFilters.query?t('results'):t('recommended')}</h2><span className="muted text-[12px]">{fmtNum(packResults.total_hits)} {t('packResultsCount')}</span></div>
              {packSearchError&&<div role="alert" className="border border-[#815350] rounded-lg p-4 text-[#e3a9a0] text-[12px] mb-3">{packSearchError}</div>}
              {packSearchLoading?<Empty icon={Search} title={t('exploring')} text={t('packTitle')}/>:
                packResults.hits.length?<div className="grid grid-cols-1 lg:grid-cols-2 gap-4">{packResults.hits.map(pack=><button key={pack.project_id} onClick={()=>void loadPackVersions(pack.project_id,pack)} className="panel p-5 text-left flex gap-4 hover:bg-[#292d32] focus-visible:outline" disabled={busy}>
                  <div className="w-16 h-16 rounded-xl shrink-0 bg-[#30353b] grid place-items-center overflow-hidden">{pack.icon_url?<img src={pack.icon_url} alt="" loading="lazy" className="w-full h-full object-cover"/>:<Archive size={23}/>}</div>
                  <div className="min-w-0 flex-1"><div className="font-semibold text-[14px]">{pack.title}</div><p className="muted text-[12px] leading-5 mt-1 line-clamp-2">{pack.description}</p><div className="text-[#a7afb9] text-[11px] mt-3 flex flex-wrap gap-3"><span><Download size={12} className="inline"/> {fmtNum(pack.downloads)}</span><span>{pack.categories.filter(c=>!['fabric','forge','neoforge','quilt'].includes(c)).slice(0,2).join(' · ')}</span></div></div>
                  <ArrowRight size={15} className="muted shrink-0 self-center"/></button>)}</div>:<Empty icon={Search} title={t('noResults')} text={t('noHits')}/>}
              {packResults.total_hits>24&&<div className="flex gap-3 items-center justify-center mt-6"><button className="btn" disabled={packFilters.offset===0} onClick={()=>setPackFilters(f=>({...f,offset:Math.max(0,f.offset-24)}))}><ArrowLeft size={15}/>{t('previous')}</button><span className="muted text-[12px]">{t('pageLabel')} {packFilters.offset/24+1}</span><button className="btn" disabled={packFilters.offset+24>=packResults.total_hits||packFilters.offset>=480} onClick={()=>setPackFilters(f=>({...f,offset:f.offset+24}))}>{t('next')}<ArrowRight size={15}/></button></div>}
            </>}
            <section className="panel p-5 mt-5 mb-5 space-y-3"><label className="label" htmlFor="pack-ref">{t('packReference')}</label><div className="flex gap-2 flex-wrap"><input id="pack-ref" disabled={busy} className="field flex-1 min-w-[210px]" value={packReference} placeholder="https://modrinth.com/modpack/..." onChange={e=>{setPackReference(e.target.value);setChosenPack(null);setPackVersions([]);setPackVersionsError('');setPackVersionId('');setPackPreview(null);}} onKeyDown={e=>{if(e.key==='Enter')void loadPackVersions(packReference,null);}}/><button className="btn" disabled={busy||!packReference.trim()} onClick={()=>void loadPackVersions(packReference,null)}><RefreshCw size={15}/>{t('packVersions')}</button></div></section>
          </>}
          {latestPackTask&&<div className="panel max-w-[950px] p-4 mt-4 space-y-2" role="status" aria-live="polite">
            <div className="flex flex-wrap justify-between gap-2 text-[12px]"><strong>{t('packProgress')}</strong><span>{latestPackTask.message}</span></div>
            {latestPackTask.total!==null&&latestPackTask.total>0&&<div className="w-full h-2 rounded bg-[#343940] overflow-hidden"><div className="h-full bg-[#b3bac4]" style={{width:`${Math.min(100,100*latestPackTask.received/latestPackTask.total)}%`}}/></div>}
            {latestPackTask.step==='error'&&<p className="text-[#e3a9a0] text-[12px]">{t('statusError')}</p>}
          </div>}
          {packPreview?<div className="panel p-6 max-w-[950px] mt-5"><div className="eyebrow mb-2">{t('packReview')}</div><h2 className="text-xl font-semibold">{packPreview.name}</h2><p className="muted text-[12px] mt-1">{t('packVersion')}: {packPreview.version_id}</p>
            <div className="grid grid-cols-1 md:grid-cols-2 gap-5 mt-6"><div><h3 className="font-semibold mb-3">{t('packFiles')} ({packPreview.files.length})</h3><div className="max-h-44 overflow-auto space-y-1">{packPreview.files.map(file=><div key={file} className="muted text-[12px] break-all">{file}</div>)}</div></div>
              <div><h3 className="font-semibold mb-3">{t('configFiles')} ({packPreview.config_files.length})</h3><div className="max-h-44 overflow-auto space-y-1">{packPreview.config_files.map(file=><div key={file} className="muted text-[12px] break-all">{file}</div>)}</div></div></div>
            {packPreview.optional_files.length>0&&<div className="mt-5 border-t border-line pt-4">
              <h3 className="font-semibold mb-2">{t('packOptional')} ({packPreview.optional_files.length})</h3>
              <p className="muted text-[12px] mb-3">{t('packOptionalHelp')}</p>
              {packPreview.optional_files.map(file=><label key={file} className="flex items-center gap-3 py-1 text-[12px] break-all cursor-pointer">
                <input type="checkbox" checked={packOptional.includes(file)} onChange={e=>setPackOptional(old=>e.target.checked?[...old,file]:old.filter(f=>f!==file))}/>{file}
              </label>)}
            </div>}
            {packPreview.conflicts.length>0&&<div role="alert" className="mt-5 border border-[#82544d] rounded-lg px-4 py-3 text-[12px] text-[#f0c1b8]">
              <strong>{t('packConflicts')}</strong>{packPreview.conflicts.slice(0,20).map(path=><p className="break-all mt-1" key={path}>{path}</p>)}
            </div>}
            {packPreview.skipped.length>0&&<div className="mt-5"><h3 className="font-semibold mb-2">{t('skipped')}</h3>{packPreview.skipped.slice(0,15).map((file,i)=><p key={i} className="muted text-[12px]">{file}</p>)}</div>}
            <p className="text-[#c7b29e] text-[12px] mt-5">{t('packWarning')}</p>
            <button className="btn btn-primary mt-5" disabled={busy||Boolean(online[packTargetId])||packPreview.conflicts.length>0} onClick={()=>void commitPack()}><Download size={15}/>{t('packImport')}</button>
          </div>:<p className="muted text-[12px] mt-5">{t('packIdle')}</p>}
        </>}

        {page==='backups'&&<>
          <ShellTitle title={t('backupTitle')} description={t('backupLead')}/>
          <section className="panel p-6 max-w-[950px] space-y-5">
            <div><label className="label">{t('backupServer')}</label><select className="field" value={backupTargetId} onChange={e=>setBackupTargetId(e.target.value)}>
              <option value="">{t('noTarget')}</option>{servers.map(s=><option key={s.id} value={s.id}>{s.name} · {s.game_version}</option>)}
            </select></div>
            <div className="flex flex-wrap gap-3 items-center"><button className="btn btn-primary" disabled={busy||!backupTargetId||Boolean(online[backupTargetId])} onClick={()=>void makeBackup()}><DatabaseBackup size={16}/>{t('backupNow')}</button>
              {online[backupTargetId]&&<p className="text-[#d7ac9e] text-[12px]">{t('backupStopped')}</p>}</div>
            {backupPolicy&&<div className="border-t border-line pt-5 space-y-4"><h3 className="font-semibold">{t('backupInterval')}</h3>
              <div className="grid sm:grid-cols-2 gap-4"><div><label className="label">{t('backupInterval')}</label><select className="field" value={backupPolicy.interval_minutes} onChange={e=>setBackupPolicy(p=>({...p!,interval_minutes:Number(e.target.value)}))}>
                {([{value:0,key:'backupDisabled'},{value:15,key:'backup15m'},{value:30,key:'backup30m'},{value:60,key:'backupHourly'},{value:360,key:'backup6h'},{value:720,key:'backup12h'},{value:1440,key:'backupDaily'}] as const).map(item=><option key={item.value} value={item.value}>{t(item.key)}</option>)}
              </select></div><div><label className="label">{t('backupRetention')}</label><input className="field" type="number" min={1} max={30} value={backupPolicy.keep_last} onChange={e=>setBackupPolicy(p=>({...p!,keep_last:Number(e.target.value)}))}/></div></div>
              <label className="flex items-center gap-2 text-[13px]"><input type="checkbox" checked={backupPolicy.backup_on_stop}
                onChange={e=>setBackupPolicy(policy=>policy?{...policy,backup_on_stop:e.target.checked}:null)}/>{t('backupOnStop')}</label>
              <p className="muted text-[12px]">{t('backupScheduleNote')}</p>
              <button className="btn" disabled={busy||backupPolicy.keep_last<1||backupPolicy.keep_last>30} onClick={()=>void saveBackupSchedule()}><Check size={15}/>{t('saveBackupPolicy')}</button>
              {backupStatus?.server_id===backupTargetId&&<div className="rounded-lg border border-line p-4 space-y-1 text-[12px]" aria-live="polite">
                <p className="font-semibold">{t('backupStatusTitle')}</p>
                <p>{t('backupLastResult')}: {t(backupStatus.last_result==='success'?'backupResultSuccess':backupStatus.last_result==='error'?'backupResultError':backupStatus.last_result==='skipped_running'?'backupResultRunning':backupStatus.last_result==='skipped_busy'?'backupResultBusy':'backupResultIdle')}{backupStatus.last_trigger?` · ${t(backupStatus.last_trigger==='stop'?'backupTriggerStop':backupStatus.last_trigger==='interval'?'backupTriggerInterval':'backupTriggerManual')}`:''}</p>
                <p>{t('backupLastAttempt')}: {backupStatus.last_attempt_at?new Date(backupStatus.last_attempt_at*1000).toLocaleString():t('backupNever')}</p>
                <p>{t('backupLastSuccess')}: {backupStatus.last_success_at?new Date(backupStatus.last_success_at*1000).toLocaleString():t('backupNever')}</p>
                <p>{t('backupNextDue')}: {backupStatus.next_due_at?new Date(backupStatus.next_due_at*1000).toLocaleString():t('backupDisabled')}</p>
                {backupStatus.last_error&&<p role="alert" className="text-[#e3a9a0] break-words">{t('backupLastError')}: {backupStatus.last_error}</p>}
              </div>}
            </div>}
          </section>
          <section className="panel p-6 mt-5 max-w-[950px] space-y-4">
            <div className="flex items-center gap-2"><CloudUpload size={18}/><h3 className="font-semibold">{t('mirrorTitle')}</h3></div>
            <p className="muted text-[12px]">{t('mirrorLead')}</p>
            {mirrorPolicy?<>
              <div><label className="label">{t('mirrorFolder')}</label>
                <div className="flex gap-2"><input className="field flex-1 min-w-0" value={mirrorPolicy.folder} readOnly placeholder={t('mirrorChooseFolder')}/>
                  <button className="btn" disabled={busy} onClick={()=>void chooseMirrorFolder()}><FolderOpen size={15}/>{t('chooseFile')}</button></div>
              </div>
              <label className="flex items-center gap-2 text-[13px]"><input type="checkbox" checked={mirrorPolicy.auto_export}
                onChange={e=>{setMirrorPolicy(p=>p?{...p,auto_export:e.target.checked}:p);setMirrorDirty(true);}}/>{t('mirrorAuto')}</label>
              <button className="btn" disabled={busy||(!mirrorPolicy.folder&&mirrorPolicy.auto_export)} onClick={()=>void saveMirrorPolicy()}><Check size={15}/>{t('mirrorSave')}</button>
              {mirrorPolicy.last_export_path&&<p className="muted text-[11px] break-all">{t('mirrorLast')}: {mirrorPolicy.last_export_path}</p>}
              {mirrorPolicy.last_error&&<p role="alert" className="text-[#e3a9a0] text-[12px]">{t('mirrorError')}: {mirrorPolicy.last_error}</p>}
            </>:<p className="muted text-[12px]">{t('backupServer')}</p>}
          </section>
          <section className="panel p-6 mt-5 max-w-[950px] space-y-3">
            <div className="flex items-center gap-2"><Archive size={18}/><h3 className="font-semibold">{t('mirrorImportTitle')}</h3></div>
            <p className="muted text-[12px]">{t('mirrorImportLead')}</p>
            <div className="flex gap-2"><input className="field min-w-0 flex-1" readOnly value={externalZip} placeholder={t('mirrorChooseZip')}/>
              <button className="btn" disabled={busy} onClick={()=>void chooseExternalZip()}><FolderOpen size={15}/>{t('chooseFile')}</button></div>
            <button className="btn" disabled={busy||!externalZip} onClick={()=>void inspectExternal()}><Search size={15}/>{t('inspect')}</button>
            {externalPreview&&<div className="border-t border-line pt-3 space-y-2">
              <p className="text-[13px]">{externalPreview.server_name} · {externalPreview.game_version} · {externalPreview.loader} · {externalPreview.file_count} {t('backupFiles')}</p>
              <p className="muted text-[11px] break-all">SHA-256: {externalPreview.sha256}</p>
              <button className="btn btn-primary" disabled={busy} onClick={()=>void restoreExternal()}><RotateCcw size={15}/>{t('backupRestore')}</button>
            </div>}
          </section>
          <section className="panel p-6 mt-5"><div className="flex flex-wrap items-center justify-between gap-3 mb-4"><div className="flex items-center gap-2"><Archive size={18}/><h3 className="font-semibold">{t('backupList')}</h3></div>
              <label className="flex items-center gap-2 text-[12px]"><input type="checkbox" checked={showAllBackups} onChange={e=>setShowAllBackups(e.target.checked)}/>{t('backupShowAll')}</label></div>
            {visibleBackups.length===0?<p className="muted text-[12px]">{t('backupEmpty')}</p>:
              <div className="space-y-3">{visibleBackups.map(record=><div key={record.id} className="flex flex-wrap justify-between items-center gap-4 border-t border-line pt-4">
                <div className="min-w-0"><div className="font-semibold text-[13px]">{record.server_name}</div>
                  <p className="muted text-[11px] mt-1">{new Date(record.created_at*1000).toLocaleString()} · {formatBytes(record.size_bytes)} · {record.file_count} {t('backupFiles')}</p>
                  <p className="muted text-[11px] break-all mt-1">{t('backupLocation')}: {record.archive_path}</p></div>
                <div className="flex flex-wrap gap-2">
                  <button className="btn" disabled={busy||mirrorDirty||!mirrorPolicy?.folder||mirrorPolicy.server_id!==record.server_id}
                    title={t('mirrorExportHint')} onClick={()=>void exportMirror(record)}><CloudUpload size={15}/>{t('mirrorExport')}</button>
                  <button className="btn" disabled={busy} onClick={()=>void restoreBackup(record)}><RotateCcw size={15}/>{t('backupRestore')}</button>
                  <button className="btn" disabled={busy} onClick={()=>void deleteStoredBackup(record)}><Trash2 size={15}/>{t('backupDelete')}</button>
                </div>
              </div>)}</div>}
          </section>
        </>}

        {page==='playit'&&<>
          <ShellTitle title={t('playitTitle')} description={t('playitLead')}/>
          <div className="max-w-[1030px] space-y-5">
            <section className="panel p-6 space-y-4">
              <div className="flex items-center gap-2"><ShieldAlert size={18} className="text-[#d7bc98]"/><h2 className="section-title">{t('playitSafetyTitle')}</h2></div>
              <p className="muted text-[12px] leading-6">{t('playitSafety')}</p>
              <div className="flex gap-2 flex-wrap">
                <button className="btn" onClick={()=>void openUrl('https://playit.gg/download').catch(e=>notify(errorText(e)))}><Download size={15}/>{t('playitDownload')} <ExternalLink size={13}/></button>
                <button className="btn" onClick={()=>void openUrl('https://playit.gg/account').catch(e=>notify(errorText(e)))}><ExternalLink size={15}/>{t('playitDashboard')}</button>
                <button className="btn btn-quiet" onClick={()=>void openUrl('https://playit.gg/terms').catch(e=>notify(errorText(e)))}>{t('playitTerms')}</button>
              </div>
            </section>
            <section className="panel p-6 space-y-4">
              <h2 className="section-title">{t('playitServer')}</h2>
              <select className="field" value={playitTargetId} onChange={e=>setPlayitTargetId(e.target.value)}>
                <option value="">{t('noTarget')}</option>{servers.map(item=><option key={item.id} value={item.id}>{item.name} · {item.game_version}</option>)}
              </select>
              {!servers.length&&<p className="muted text-[12px]">{t('playitNeedServer')}</p>}
              {playitLink&&<>
                <div className="grid gap-3 md:grid-cols-3 xl:grid-cols-4">
                  <div className="rounded-lg border border-line p-4"><p className="label">{t('playitLocalPort')}</p><p className="font-semibold">{playitLink.local_port??t('playitUnknown')}</p></div>
                  <div className="rounded-lg border border-line p-4"><p className="label">{t('onlineAuth')}</p><p className="font-semibold">{playitLink.online_mode===null?t('playitUnknown'):playitLink.online_mode?t('on'):t('off')}</p></div>
                  <div className="rounded-lg border border-line p-4"><p className="label">{t('whitelist')}</p><p className="font-semibold">{playitLink.whitelist===null?t('playitUnknown'):playitLink.whitelist?t('on'):t('off')}</p></div>
                  <div className="rounded-lg border border-line p-4"><p className="label">{t('playitStatusLookup')}</p><p className="font-semibold break-all">{playitLink.public_address||t('playitNoAddress')}</p></div>
                </div>
                {playitLink.online_mode!==true&&<p className="text-[#e5b99f] text-[12px]">{t('playitAuthRequired')}</p>}
                {playitLink.whitelist!==true&&<p className="text-[#d7bd94] text-[12px]">{t('playitWhitelistHint')}</p>}
                <div><label className="label">{t('playitAddress')}</label>
                  <div className="flex gap-2 flex-wrap"><input className="field flex-1 min-w-[240px]" value={playitAddress} onChange={e=>{setPlayitAddress(e.target.value);setPlayitPublicStatus(null);}} placeholder="example.playit.gg:12345"/>
                    <button className="btn" disabled={busy||playitLink.public_address===playitAddress} onClick={()=>void savePlayitAddress()}><Check size={16}/>{t('saveChanges')}</button>
                    <button className="btn" disabled={busy||!playitAddress.trim()} onClick={()=>void loadPlayitPublicStatus()}><RefreshCw size={15}/>{t('playitFetchInfo')}</button></div>
                  <p className="muted text-[11px] mt-2">{t('playitAddressHint')}</p></div>
                {playitPublicStatus&&<div className="rounded-xl border border-line overflow-hidden">
                  <div className="px-5 py-4 border-b border-line flex items-center justify-between gap-4 flex-wrap">
                    <div><h3 className="font-semibold text-[15px]">{t('playitStatusPanel')}</h3><p className="muted text-[11px] mt-1">{t('playitStatusSource')} {playitPublicStatus.source}</p></div>
                    <span className={`pill ${playitPublicStatus.online?'pill-on':''}`}>{playitPublicStatus.online?t('started'):t('stopped')}</span>
                  </div>
                  <div className="px-5 py-3 border-b border-line text-[12px] space-y-1">
                    <p className="muted">{t('pingDirectHint')}</p>
                    {playitPublicStatus.error_kind&&<p role="alert" className="text-[#e3a9a0]">{t('pingErrorPrefix')}: {t(playitPublicStatus.error_kind==='timeout'?'pingTimeout':playitPublicStatus.error_kind==='refused'?'pingRefused':playitPublicStatus.error_kind==='dns'?'pingDns':playitPublicStatus.error_kind==='protocol'?'pingProtocol':'pingNetwork')} {playitPublicStatus.error_message&&<span className="block mt-1 opacity-70 break-all">{playitPublicStatus.error_message}</span>}</p>}
                    <p>{t('pingChecked')}: {new Date(playitPublicStatus.checked_at_ms).toLocaleString()}</p>
                  </div>
                  <div className="grid md:grid-cols-[132px,1fr]">
                    <div className="border-b md:border-b-0 md:border-r border-line bg-[#191c20] p-5 flex items-center justify-center min-h-[140px]">
                      {playitPublicStatus.icon_data_url?<img src={playitPublicStatus.icon_data_url} alt="Server icon" className="w-20 h-20 rounded-lg image-render-pixel"/>:<div className="w-20 h-20 rounded-lg border border-dashed border-line grid place-items-center muted text-[12px]">N/A</div>}
                    </div>
                    <div className="divide-y divide-line">
                      {[
                        [t('playitStatusHost'), playitPublicStatus.host],
                        [t('playitStatusPort'), String(playitPublicStatus.port)],
                        [t('pingLatency'), playitPublicStatus.latency_ms===null?'—':`${playitPublicStatus.latency_ms} ms`],
                        [t('motd'), playitPublicStatus.motd_lines.length?playitPublicStatus.motd_lines.join(' / '):'N/A'],
                        [t('gameVersion'), playitPublicStatus.version_text],
                        [t('playitPlayers'), playitPublicStatus.players_online===null?'N/A':`${playitPublicStatus.players_online} / ${playitPublicStatus.players_max??'?'}`],
                        [t('pingPlayerSample'), playitPublicStatus.player_sample.length?playitPublicStatus.player_sample.join(', '):'—'],
                        [t('playitProtocolVersion'), playitPublicStatus.protocol_version===null?'N/A':String(playitPublicStatus.protocol_version)],
                        [t('playitSrvRecord'), playitPublicStatus.srv_record||'—'],
                      ].map(([label,value])=><div key={String(label)} className="grid md:grid-cols-[180px,1fr] gap-3 px-5 py-3 text-[13px]">
                        <div className="font-semibold">{label}</div><div className="min-w-0 break-words">{value}</div>
                      </div>)}
                    </div>
                  </div>
                </div>}
              </>}
            </section>
            <section className="panel p-6 space-y-4">
              <h2 className="section-title">{t('playitAutoTitle')}</h2>
              <p className="muted text-[12px]">{t('playitAutoLead')}</p>
              {playitAutoPolicy&&<>
                {!playitAutoPolicy.supported&&<p className="text-[12px] text-[#e7ccaa]">{t('playitAutoUnsupported')}</p>}
                <label className="flex gap-3 items-center text-[13px] cursor-pointer">
                  <input type="checkbox" checked={playitAutoDraft.auto_start} disabled={busy||!playitAutoPolicy.supported}
                    onChange={e=>setPlayitAutoDraft({auto_start:e.target.checked,auto_stop:e.target.checked?playitAutoDraft.auto_stop:false})}/>
                  {t('playitAutoStart')}
                </label>
                <label className="flex gap-3 items-center text-[13px] cursor-pointer">
                  <input type="checkbox" checked={playitAutoDraft.auto_stop} disabled={busy||!playitAutoPolicy.supported||!playitAutoDraft.auto_start}
                    onChange={e=>setPlayitAutoDraft(d=>({...d,auto_stop:e.target.checked}))}/>
                  {t('playitAutoStop')}
                </label>
                <p className="muted text-[11px]">{t('playitAutoSafety')}</p>
                <button type="button" className="btn btn-primary" disabled={busy||!playitAutoPolicy.supported||((playitAutoDraft.auto_start||playitAutoDraft.auto_stop)&&!playitAck)||
                  (playitAutoDraft.auto_start===playitAutoPolicy.auto_start&&playitAutoDraft.auto_stop===playitAutoPolicy.auto_stop)}
                  onClick={()=>void savePlayitAutomation()}><Save size={15}/>{t('playitAutoSave')}</button>
                {playitAutoReport?.last_event&&<div className="rounded-lg border border-line bg-[#1a1e22] p-3 text-[12px] break-words"><strong>{t('playitAutoLast')}:</strong> {playitAutoReport.last_event}</div>}
              </>}
              <p className="muted text-[11px]">{t('playitAutoAckHint')}</p>
            </section>
            <section className="panel p-6 space-y-4">
              <h2 className="section-title">{t('playitAgentTitle')}</h2>
              <p className="muted text-[12px]">{t('playitAgentHelp')}</p>
              <label className="label">{t('playitExecutable')}</label>
              <div className="flex gap-2 flex-wrap"><input className="field flex-1 min-w-[240px]" value={settings?.playit_executable||'playit'}
                onChange={e=>setSettings(old=>old?{...old,playit_executable:e.target.value}:old)}/>
                <button className="btn" onClick={()=>void choosePlayitExecutable()}><FolderOpen size={16}/>{t('chooseFile')}</button>
                <button className="btn" disabled={busy||!settings} onClick={()=>void savePlayitExecutable()}><Check size={15}/>{t('playitSaveBinary')}</button>
              </div>
              <div className="flex flex-wrap gap-2 items-center">
                <button className="btn" disabled={busy} onClick={()=>void checkPlayitAgent()}><RefreshCw size={15}/>{t('playitCheck')}</button>
                <button className="btn" disabled={busy||!playitTargetId||!playitAck} onClick={()=>void controlPlayit('status')}><Activity size={15}/>{t('playitStatusAction')}</button>
                <button className="btn btn-primary" disabled={busy||!playitTargetId||!playitLink||playitLink.online_mode!==true||!playitLink.local_port||!playitAck}
                  onClick={()=>void controlPlayit('start')}><Play size={15}/>{t('playitStart')}</button>
                <button className="btn" disabled={busy||!playitTargetId||!playitAck} onClick={()=>void controlPlayit('stop')}><Square size={15}/>{t('playitStop')}</button>
                <button className="btn" disabled={busy||!playitTargetId||!playitAck} onClick={()=>void controlPlayit('restart')}><RotateCcw size={15}/>{t('restart')}</button>
                <button className="btn" disabled={busy} onClick={()=>void loadPlayitLogs()}><Terminal size={15}/>{t('playitLogs')}</button>
              </div>
              {playitAgent&&<>
                <div className="grid gap-3 md:grid-cols-2 xl:grid-cols-3">
                  <div className="rounded-lg border border-line p-4"><p className="label">{t('playitControlMode')}</p><p className="font-semibold">{playitAgent.control_mode||t('playitUnknown')}</p></div>
                  <div className="rounded-lg border border-line p-4"><p className="label">{t('playitDetectedService')}</p><p className="font-semibold">{playitAgent.detected_service||'N/A'}</p></div>
                  <div className="rounded-lg border border-line p-4"><p className="label">{t('playitCliVersion')}</p><p className="font-semibold break-all">{playitAgent.cli_version||'N/A'}</p></div>
                </div>
                <div className="rounded-lg border border-line p-4 text-[12px] leading-6">
                  <div className="font-semibold mb-2">{t('playitLastResult')}</div>
                  <div className="muted">{playitAgent.message}</div>
                </div>
                <div className="grid gap-3 xl:grid-cols-2">
                  <div className="rounded-lg border border-line p-4 text-[12px] leading-6"><div className="label mb-1">{t('playitStatusAction')}</div><code className="break-all">{playitAgent.status_command}</code></div>
                  <div className="rounded-lg border border-line p-4 text-[12px] leading-6"><div className="label mb-1">{t('playitStart')}</div><code className="break-all">{playitAgent.start_command}</code></div>
                  <div className="rounded-lg border border-line p-4 text-[12px] leading-6"><div className="label mb-1">{t('playitStop')}</div><code className="break-all">{playitAgent.stop_command}</code></div>
                  <div className="rounded-lg border border-line p-4 text-[12px] leading-6"><div className="label mb-1">{t('restart')}</div><code className="break-all">{playitAgent.restart_command}</code></div>
                </div>
                {playitAgent.log_command&&<div className="rounded-lg border border-line p-4 text-[12px] leading-6"><div className="label mb-1">{t('playitLogs')}</div><code className="break-all">{playitAgent.log_command}</code></div>}
              </>}
              {playitAgent&&<p className="muted text-[12px]">{t('playitStatusCaveat')}</p>}
              <label className="flex items-start gap-3 rounded-lg border border-line p-4 text-[12px] leading-5 cursor-pointer">
                <input className="mt-0.5" type="checkbox" checked={playitAck} onChange={e=>setPlayitAck(e.target.checked)}/>{t('playitGlobalWarning')}
              </label>
              <p className="muted text-[11px]">{t('playitServiceNote')}</p>
              {playitLogs&&<div className="rounded-lg border border-line overflow-hidden">
                <div className="px-4 py-3 border-b border-line flex items-center justify-between gap-3"><div><div className="font-semibold text-[13px]">{t('playitLogs')}</div><div className="muted text-[11px]">{playitLogs.message}</div></div></div>
                <p className="muted px-4 pt-2 text-[11px]">{t('logsSharingPrivacy')}</p>
                <pre className="m-0 p-4 text-[11px] leading-5 overflow-auto max-h-[280px] bg-[#16181b] whitespace-pre-wrap break-words">{playitLogs.lines.length?playitLogs.lines.join('\n'):playitLogs.command||'N/A'}</pre>
              </div>}
            </section>
          </div>
        </>}

        {page==='downloads'&&<><ShellTitle title={t('downloads')} description={t('downloadsLead')}/>
          {progress.length?<div className="panel divide-y divide-line">{progress.map(item=><div className="p-5" key={item.id}><div className="flex justify-between gap-4 mb-3"><div className="flex gap-3 items-center"><Download size={18}/>{item.message}</div>
            <span className="pill">{item.step==='complete'?t('statusComplete'):item.step==='error'?t('statusError'):item.step==='install'?t('statusInstalling'):t('statusDownloading')}</span></div>
            {item.total&&<div className="w-full h-1.5 rounded bg-[#343940] overflow-hidden"><div className="bg-[#b3bac4] h-full" style={{width:`${Math.min(100,100*item.received/item.total)}%`}}/></div>}
            <div className="muted text-[11px] mt-2">{item.id.startsWith('modpack-install-')?`${item.received} / ${item.total??'?'} ${t('packItems')}`:`${formatBytes(item.received)} ${item.total?`/ ${formatBytes(item.total)}`:''}`}</div></div>)}</div>:
            <Empty icon={Download} title={t('noDownloads')} text={t('downloadsHint')}/>}
        </>}

        {page==='settings'&&<><ShellTitle title={t('settingsTitle')} description={t('settingsLead')}/>
          {settings?<form onSubmit={e=>void saveSettings(e)} className="max-w-[900px] space-y-5">
            <section className="panel p-6"><h2 className="section-title mb-5">{t('general')}</h2><div className="grid grid-cols-1 md:grid-cols-2 gap-5">
              <div><label className="label">{t('theme')}</label><select className="field" value={settings.theme} onChange={e=>setSettings(s=>({...s!,theme:e.target.value}))}><option value="dark">{t('dark')}</option><option value="system">{t('systemTheme')}</option></select></div>
              <div><label className="label">{t('language')}</label><select className="field" value={settings.language} onChange={e=>setSettings(s=>({...s!,language:e.target.value}))}><option value="en">English</option><option value="tr">Türkçe</option></select></div>
              <label className="flex items-center gap-3 cursor-pointer"><input type="checkbox" checked={settings.notify} onChange={e=>setSettings(s=>({...s!,notify:e.target.checked}))}/>{t('notifications')}</label></div></section>
            <section className="panel p-6 space-y-5"><h2 className="section-title">{t('foldersJava')}</h2>
              <div><label className="label">{t('defaultDir')}</label><input className="field" value={settings.server_directory} onChange={e=>setSettings(s=>({...s!,server_directory:e.target.value}))}/></div>
              <div><label className="label">{t('downloadDir')}</label><input className="field" value={settings.download_directory} onChange={e=>setSettings(s=>({...s!,download_directory:e.target.value}))}/></div>
              <div><label className="label">{t('javaPath')}</label><input className="field" value={settings.java_path} onChange={e=>setSettings(s=>({...s!,java_path:e.target.value}))}/></div>
              <div><label className="label">{t('defaultMemory')}</label><input className="field" type="number" min={512} max={65536} value={settings.memory_mb} onChange={e=>setSettings(s=>({...s!,memory_mb:Number(e.target.value)}))}/></div>
              <div><label className="label">{t('downloadBehavior')}</label><select className="field" disabled value="manual"><option value="manual">{t('manual')}</option></select></div>
            </section><button type="submit" className="btn btn-primary" disabled={busy}><Check size={16}/>{t('saveSettings')}</button>
          </form>:<p className="muted">{t('busy')}</p>}
        </>}

        {page==='about'&&<><section className="panel max-w-[800px] p-5 mb-5 space-y-3" aria-label={t('updateTitle')}>
          <h2 className="section-title">{t('updateTitle')}</h2>
          <p className="text-[12px] muted">{t('updateInfo')}</p>
          <p className="text-[12px]">{updateCheck?.channel==='private'?t('updatePrivate'):updateCheck?.status==='available'?`${t('updateAvailable')}: ${updateCheck.latest_version}`:updateCheck?.status==='current'?t('updateCurrent'):updateCheck?.status==='disabled'?t('updateDisabled'):updateCheck?.status==='unavailable'?t('updateOffline'):''}</p>
          {updateCheck?.status==='unavailable'&&<p className="text-[11px] muted">{updateCheck.message}</p>}
          {installReadiness&&<p className="text-[11px] muted">{t('updateSignedStatus')}: {installReadiness.reason}</p>}
          <div className="flex gap-2 flex-wrap"><button type="button" className="btn" disabled={updateChecking} onClick={()=>void checkApplicationUpdate()}><RefreshCw size={14}/>{updateChecking?t('updateChecking'):t('updateCheck')}</button>
            {updateCheck?.status==='available'&&updateCheck.release_url&&<button type="button" className="btn" onClick={()=>void openUpdateRelease()}><ExternalLink size={14}/>{t('updateRelease')}</button>}
            {updateCheck?.status==='available'&&!updateCheck.skipped&&<button type="button" className="btn" onClick={()=>void showInstallDialog()}><ShieldCheck size={14}/>{t('updateInstallButton')}</button>}
          </div>
        </section>
        <section className="panel max-w-[800px] p-5 mb-5 space-y-3" aria-label={t('recoveryTitle')}>
          <h2 className="section-title">{t('recoveryTitle')}</h2>
          <p className="muted text-[12px]">{t('recoveryLead')}</p>
          <div className="flex gap-2 flex-wrap">
            <button type="button" className="btn btn-primary" onClick={()=>void createRecoveryPoint()} disabled={recoveryBusy}><DatabaseBackup size={14}/>{t('recoveryCreate')}</button>
            <button type="button" className="btn" onClick={()=>void refreshRecoveryPoints()} disabled={recoveryBusy}><ShieldCheck size={14}/>{t('recoveryRefresh')}</button>
            <button type="button" className="btn" onClick={()=>void openRecoveryFolder()}><FolderOpen size={14}/>{t('recoveryOpen')}</button>
          </div>
          {recoveryError&&<p className="text-[#e5a8a0] text-[12px]" role="alert">{recoveryError}</p>}
          {!recoveryBusy&&!recoveryError&&!recoveryPoints.length&&<p className="muted text-[12px]">{t('recoveryEmpty')}</p>}
          <div className="space-y-2">{recoveryPoints.map(point=><div key={point.id} className="border border-line rounded-lg p-3 text-[12px] space-y-1">
            <div className="flex items-center justify-between gap-2 flex-wrap"><span className="font-semibold">{t('recoveryFrom')}: {point.from_version||'?'}</span>
              <span className={point.verified?'text-[#9dc7ac]':'text-[#e5a8a0]'}>{point.verified?t('recoveryVerified'):t('recoveryDamaged')}</span></div>
            <p>{t('recoveryTo')}: {point.target_version||'?'} · {point.created_unix_ms?new Date(point.created_unix_ms).toLocaleString():'—'}</p>
            <p className="muted break-words">{point.detail}</p>
            <p className="muted break-all">{point.directory}</p>
            <p className="muted">{point.verified&&point.previous_appimage_saved?t('recoveryAppImage'):t('recoveryNoAppImage')}</p>
          </div>)}</div>
          <p className="muted text-[11px]">{t('recoveryManual')}</p>
        </section><ShellTitle title={t('aboutTitle')} description={t('aboutLead')}/><div className="panel max-w-[800px] p-8"><div className="flex gap-4 items-center"><div className="w-14 h-14 border border-[#737985] rounded-xl grid place-items-center text-2xl font-bold">M</div><div><h2 className="text-xl font-semibold">MOBS — Minecraft Open Build System</h2><p className="muted text-[12px] mt-1">v0.8.0-rc.9 · Tauri 2 / Rust / React / TypeScript</p></div></div>
          <p className="muted mt-7 leading-7">{t('aboutDesc')}</p><div className="border-t border-line mt-6 pt-5 text-[13px] space-y-3"><p><span className="muted">{t('developer')}:</span> omerk-c</p>
            <button className="underline underline-offset-4" onClick={()=>void openUrl('https://github.com/omerk-c/MOBS-OSS').catch(e=>notify(errorText(e)))}>github.com/omerk-c/MOBS-OSS <ExternalLink size={12} className="inline"/></button>
            <p className="muted">{t('license')}</p><p className="muted">{t('disclaimer')}</p></div></div>
        </>}
      </div>
    </div></main>
    {installDialog&&<Modal title={t('updateInstallTitle')} onClose={()=>{if(!installBusy)setInstallDialog(false);}}>
      <p className="text-[13px] mb-3">{t('updateInstallWarning')}</p>
      <p className="text-[12px] muted mb-2">{t('updateTarget')}: <strong>{updateCheck?.latest_version||'—'}</strong></p>
      <div className="border border-line rounded-lg p-3 mb-4 text-[12px]">
        <div>{t('updateSignedStatus')}: {installReadiness?.reason||t('updateChecking')}</div>
        <p className="muted mt-2">{t('updateServerSafety')}</p>
      </div>
      {installProgress&&<div role="status" className="border border-line rounded-lg p-3 mb-3 space-y-2">
        <div className="text-[12px]">{installProgress.message}</div>
        {installProgress.total!==null&&installProgress.total>0&&<div className="h-2 bg-[#363a40] rounded-full overflow-hidden"><div className="h-full bg-[#94bbcf]" style={{width:`${Math.min(100,Math.round(100*installProgress.received/installProgress.total))}%`}}/></div>}
        <p className="muted text-[11px]">{installProgress.received>0?formatBytes(installProgress.received):''}{installProgress.total?` / ${formatBytes(installProgress.total)}`:''}</p>
      </div>}
      {installError&&<p className="text-[#e5a8a0] text-[12px] mb-3" role="alert">{installError}</p>}
      <label className="flex items-start gap-2 text-[12px] mb-5"><input type="checkbox" checked={installApproved} disabled={installBusy} onChange={e=>setInstallApproved(e.target.checked)}/>{t('updateInstallAgree')}</label>
      <div className="flex gap-3 justify-end"><button className="btn" disabled={installBusy} onClick={()=>setInstallDialog(false)}>{t('cancel')}</button>
        <button className="btn btn-primary" disabled={!installReadiness?.enabled||!installApproved||installBusy||!updateCheck?.release_tag} onClick={()=>void confirmSignedUpdate()}>
          {installBusy?<LoaderCircle size={14} className="animate-spin"/>:<ShieldCheck size={14}/>} {t('updateInstallButton')}
        </button></div>
    </Modal>}
    {importOpen&&<Modal title={t('importTitle')} onClose={()=>{setImportOpen(false);setImportPreview(null);}}>
      <p className="muted text-[12px] mb-5">{t('importLead')}</p>
      <label className="label">{t('importFolder')}</label><div className="flex gap-2 mb-4"><input className="field flex-1" value={importFolder} onChange={e=>{setImportFolder(e.target.value);setImportPreview(null);}}/>
        <button className="btn" onClick={()=>void chooseImportFolder()}><FolderOpen size={15}/></button></div>
      <button className="btn" disabled={busy||!importFolder.trim()} onClick={()=>void inspectImport()}><Search size={15}/>{t('inspectFolder')}</button>
      {importPreview&&<div className="border-t border-line mt-5 pt-4 space-y-4">
        <div className="text-[11px] muted break-all">{importPreview.folder}</div>
        {!importPreview.has_properties&&<p className="text-[#c9b59d] text-[12px]">{t('importNoProperties')}</p>}
        {!importPreview.eula_accepted&&<p className="text-[#c9b59d] text-[12px]">{t('importEula')}</p>}
        <div className="grid sm:grid-cols-2 gap-4"><div><label className="label">{t('serverName')}</label><input className="field" value={importInput.name} onChange={e=>setImportInput(i=>({...i,name:e.target.value}))}/></div>
          <div><label className="label">{t('gameVersion')}</label><input className="field" value={importInput.game_version} placeholder="1.21.1 / 26.3" onChange={e=>setImportInput(i=>({...i,game_version:e.target.value}))}/></div>
          <div><label className="label">{t('loader')}</label><input className="field" readOnly value={importInput.loader}/></div>
          <div><label className="label">{t('loaderVersion')}</label><input className="field" value={importInput.loader_version} placeholder="0.16.14" onChange={e=>setImportInput(i=>({...i,loader_version:e.target.value}))}/></div>
          <div className="sm:col-span-2"><label className="label">{t('importCandidate')}</label><select className="field" value={importInput.launch_target} onChange={e=>{const candidate=importPreview.candidates.find(c=>c.target===e.target.value);if(candidate)setImportInput(i=>({...i,launch_target:candidate.target,launch_kind:candidate.kind,loader:candidate.loader_hint}));}}>
            {importPreview.candidates.map(c=><option key={c.target} value={c.target}>{c.loader_hint} · {c.kind} · {c.target}</option>)}
          </select></div>
          <div><label className="label">{t('javaPath')}</label><input className="field" value={importInput.java_path} onChange={e=>setImportInput(i=>({...i,java_path:e.target.value}))}/></div>
          <div><label className="label">{t('memory')} (MB)</label><input className="field" type="number" min={512} max={65536} value={importInput.memory_mb} onChange={e=>setImportInput(i=>({...i,memory_mb:Number(e.target.value)}))}/></div>
        </div>
        <p className="muted text-[12px]">{t('importHint')}</p>
        <button className="btn btn-primary" disabled={busy||!importInput.name.trim()||!importInput.game_version||!importInput.loader_version||!importInput.launch_target} onClick={()=>void commitImport()}><FolderOpen size={15}/>{t('importSubmit')}</button>
      </div>}
    </Modal>}
    {deleteChoice&&selected&&<Modal title={t('deleteTitle')} onClose={()=>setDeleteChoice(null)}>
      <p className="muted text-[13px] leading-6 mb-5">{t('deleteExplainer')}</p>
      <div className="space-y-3 mb-5">{([{value:'entry',key:'unregister',icon:Trash2},{value:'archive',key:'archive',icon:HardDrive},{value:'permanent',key:'permanentDelete',icon:Trash2}] as const).map(item=><label key={item.value} className="flex items-center gap-3 p-4 border border-line rounded-lg cursor-pointer hover:bg-[#303338]">
        <input type="radio" name="delete-mode" checked={deleteChoice===item.value} onChange={()=>setDeleteChoice(item.value)}/><item.icon size={18}/><span>{t(item.key)}</span></label>)}</div>
      <label className="label">{t('confirmName')}: <strong>{selected.name}</strong></label><input className="field" autoFocus value={confirmName} onChange={e=>setConfirmName(e.target.value)}/>
      {deleteChoice==='permanent'&&<div className="border border-[#85504b] bg-[#382622] p-4 rounded-lg mt-4 space-y-3">
        <p className="text-[#ffc7be] text-[12px]">{t('deletePermanentWarning')}</p>
        <label className="label">{t('exactFolder')}: <strong className="break-all">{selected.folder}</strong></label>
        <input className="field" value={confirmPath} onChange={e=>setConfirmPath(e.target.value)} placeholder={selected.folder}/>
        <label className="flex items-center gap-3 text-[12px]"><input type="checkbox" checked={permanentUnderstand} onChange={e=>setPermanentUnderstand(e.target.checked)}/>{t('permanentAcknowledgement')}</label>
      </div>}
      {online[selected.id]&&<p className="text-[#daa69e] text-[12px] mt-3">{t('deletionBlocked')}</p>}
      <div className="flex gap-3 justify-end mt-6"><button className="btn" onClick={()=>setDeleteChoice(null)}>{t('cancel')}</button>
        <button className="btn border-[#865754] text-[#f0bdb6]" disabled={busy||confirmName!==selected.name||Boolean(online[selected.id])||(deleteChoice==='permanent'&&(!permanentUnderstand||confirmPath!==selected.folder))} onClick={()=>void removeServer()}><Trash2 size={16}/>{t('confirmRemove')}</button></div>
    </Modal>}
    {modPlan&&<Modal title={t('depTitle')} onClose={()=>setModPlan(null)}>
      <p className="muted mb-4 text-[13px]">{t('depLead')}</p>
      <div className="space-y-2 max-h-[340px] overflow-y-auto">{modPlan.mods.map(item=><div key={item.version_id} className="border border-line bg-[#272a2f] rounded-lg p-3 flex justify-between gap-4">
        <div><div className="font-semibold">{item.title} · {item.version_number}</div><div className="muted text-[11px] mt-1">{item.filename}</div><div className="muted text-[11px]">{t('requiredBy')}: {item.required_by}</div>
          {item.already_installed&&<div className="text-[#bbd2ba] text-[11px] mt-1">{t('alreadyInstalled')}</div>}</div><Check size={16} className="shrink-0"/></div>)}</div>
      <p className="mt-4 text-[#c7b29e] text-[12px]">{t('depUncertain')}</p>
      {modPlan.warnings.map((warning,i)=><p key={i} className="muted text-[12px] mt-2">• {warning}</p>)}
      <div className="flex gap-3 justify-end mt-6"><button className="btn" onClick={()=>setModPlan(null)}>{t('cancel')}</button>
        <button className="btn btn-primary" disabled={busy||Boolean(online[modPlan.server_id])||!canInstall} onClick={()=>void commitModPlan()}><Download size={16}/>{t('confirmInstall')}</button></div>
    </Modal>}
    {restartViews.length>0&&<div className="fixed bottom-16 right-5 z-[60] flex max-w-sm flex-col gap-2">
      {restartViews.map(job=><div key={job.id} role="status" className="flex items-center gap-3 rounded-lg border border-line bg-[#292d32] px-4 py-3 text-[12px] shadow-xl">
        <LoaderCircle size={16} className="animate-spin shrink-0"/><div><strong>{job.name}</strong><div>{job.cancelRequested?t('restartCanceling'):t('restartWaiting')}</div></div>
        <button className="btn" disabled={job.cancelRequested} onClick={()=>void cancelRestart(job.id)}>{t('cancel')}</button>
      </div>)}
    </div>}
    {busy&&<div role="status" className="fixed bottom-5 right-5 z-[60] flex items-center gap-2 rounded-lg border border-line bg-[#292d32] px-4 py-3 text-[12px] shadow-xl"><LoaderCircle size={16} className="animate-spin"/>{busyText}</div>}
  </div>;
}
export default App;
