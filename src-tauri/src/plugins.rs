//! Server plugins: Modrinth discovery, explicit review, verified staging and reversible management.
//! The Bukkit family is intentionally separate from Fabric/Forge mods.
use crate::{model::Server,storage,AppState};
use futures_util::StreamExt;
use rusqlite::params;
use serde::{de::DeserializeOwned,Deserialize,Serialize};
use sha2::{Digest,Sha256,Sha512};
use std::{collections::HashMap,fs,io::Read,path::{Path,PathBuf},time::Duration};
use tauri::State;
use tokio::{fs::File,io::AsyncWriteExt};

const API:&str="https://api.modrinth.com/v2";
const MAX_API:usize=6_000_000;
const MAX_PLUGIN:u64=100_000_000;
const PLUGIN_CATEGORIES:&[&str]=&["adventure","economy","game-mechanics","library","management","minigame","optimization","social","storage","technology","utility","worldgen","decoration","equipment","mobs"];

#[derive(Deserialize,Serialize,Clone)] pub struct PluginHit {
    pub project_id:String,pub title:String,pub description:String,pub icon_url:Option<String>,
    #[serde(default)] pub categories:Vec<String>,#[serde(default)] pub downloads:u64,#[serde(default)] pub follows:u64,
}
#[derive(Deserialize)] struct Hits {hits:Vec<PluginHit>,total_hits:u64}
#[derive(Deserialize)] pub struct PluginFilters {pub query:String,pub game_version:Option<String>,pub loader:Option<String>,pub category:Option<String>,pub sort:String,pub offset:u32}
#[derive(Serialize)] pub struct PluginSearch {pub hits:Vec<PluginHit>,pub total_hits:u64}
#[derive(Deserialize,Serialize,Clone)] pub struct PluginFile {pub filename:String,pub url:String,#[serde(default)] pub primary:bool,#[serde(default)] pub hashes:HashMap<String,String>}
#[derive(Deserialize,Serialize,Clone)] pub struct PluginDependency {pub project_id:Option<String>,pub version_id:Option<String>,pub dependency_type:String}
#[derive(Deserialize,Serialize,Clone)] pub struct PluginVersion {
    pub id:String,pub project_id:Option<String>,pub version_number:String,
    #[serde(default)] pub version_type:String,#[serde(default)] pub game_versions:Vec<String>,
    #[serde(default)] pub loaders:Vec<String>,#[serde(default)] pub files:Vec<PluginFile>,
    #[serde(default)] pub dependencies:Vec<PluginDependency>,
}
#[derive(Deserialize)] struct RemoteProject {id:String,project_type:String,#[serde(default)] loaders:Vec<String>}
#[derive(Serialize)] pub struct PluginPlan {
    pub server_id:String,pub project_id:String,pub version_id:String,pub version_number:String,
    pub filename:String,pub operation:String,pub previous_filename:Option<String>,
    pub previous_version:Option<String>,pub dependencies:Vec<String>,pub warnings:Vec<String>,pub fingerprint:String,
}
#[derive(Serialize)] pub struct InstalledPlugin {
    pub filename:String,pub enabled:bool,pub managed:bool,
    pub project_id:Option<String>,pub version_id:Option<String>,pub version_number:Option<String>,
}
#[derive(Serialize)] pub struct PluginUpdate {pub project_id:String,pub filename:String,pub current_version:String,pub available_version:String,pub version_id:String}
#[derive(Clone)] struct Managed {project_id:String,version_id:String,version_number:String,filename:String,sha512:String}

fn valid_id(value:&str)->bool{!value.is_empty()&&value.len()<=48&&value.bytes().all(|b|b.is_ascii_alphanumeric())}
fn valid_game(value:&str)->bool{!value.is_empty()&&value.len()<=70&&value.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-+".contains(&b))}
fn valid_filename(value:&str)->bool{
    value.len()>4&&value.len()<=200&&value.ends_with(".jar")&&value.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-+".contains(&b))
}
fn supported(loader:&str)->bool{matches!(loader,"paper"|"spigot"|"purpur")}
fn loader_options(loader:&str)->&'static [&'static str]{
    match loader {"spigot"=>&["spigot","bukkit"],"paper"=>&["paper","spigot","bukkit"],"purpur"=>&["purpur","paper","spigot","bukkit"],_=>&[]}
}
fn compatible(server:&Server,version:&PluginVersion)->bool{
    supported(&server.loader)&&version.game_versions.contains(&server.game_version)&&
        version.loaders.iter().any(|loader|loader_options(&server.loader).contains(&loader.as_str()))
}
fn cdn(raw:&str)->Result<url::Url,String>{
    let u=url::Url::parse(raw).map_err(|_|"Invalid plugin download URL")?;
    if u.scheme()!="https"||u.host_str()!=Some("cdn.modrinth.com")||u.port().is_some()||!u.username().is_empty()||u.password().is_some(){
        return Err("Plugins must download from the official Modrinth CDN".into());
    }
    Ok(u)
}
fn choose_file(version:&PluginVersion)->Result<(PluginFile,String),String>{
    let file=version.files.iter().filter(|file|valid_filename(&file.filename))
        .find(|file|file.primary).or_else(||version.files.iter().find(|file|valid_filename(&file.filename)))
        .ok_or("The selected version does not contain a safe plugin JAR")?;
    cdn(&file.url)?;
    let hash=file.hashes.get("sha512").ok_or("A SHA-512 checksum is required")?;
    if hash.len()!=128||!hash.bytes().all(|c|c.is_ascii_hexdigit()){return Err("Invalid SHA-512 checksum".into());}
    Ok((file.clone(),hash.to_ascii_lowercase()))
}
async fn api_json<T:DeserializeOwned>(response:reqwest::Response)->Result<T,String>{
    let response=response.error_for_status().map_err(|e|format!("Modrinth API: {e}"))?;
    if response.content_length().is_some_and(|n|n>MAX_API as u64){return Err("Modrinth API response exceeds size limit".into());}
    let bytes=response.bytes().await.map_err(|e|e.to_string())?;
    if bytes.len()>MAX_API{return Err("Modrinth API response exceeds size limit".into());}
    serde_json::from_slice(&bytes).map_err(|e|format!("Invalid Modrinth API response: {e}"))
}
async fn get_version(http:&reqwest::Client,id:&str)->Result<PluginVersion,String>{
    if !valid_id(id){return Err("Invalid plugin version ID".into());}
    let v:PluginVersion=api_json(http.get(format!("{API}/version/{id}")).send().await.map_err(|e|e.to_string())?).await?;
    if v.id!=id||!v.project_id.as_deref().is_some_and(valid_id){return Err("Invalid plugin version metadata".into());}
    Ok(v)
}
async fn get_project(http:&reqwest::Client,id:&str)->Result<RemoteProject,String>{
    if !valid_id(id){return Err("Invalid plugin project ID".into());}
    let info:RemoteProject=api_json(http.get(format!("{API}/project/{id}")).send().await.map_err(|e|e.to_string())?).await?;
    if info.id!=id||!(info.project_type=="plugin"||info.project_type=="mod"&&info.loaders.iter().any(|loader|loader_options("purpur").contains(&loader.as_str()))){
        return Err("The selected project is not a server plugin".into());
    }
    Ok(info)
}
fn server(state:&AppState,id:&str)->Result<Server,String>{
    let db=state.db.lock().map_err(|_|"Database locked".to_string())?;
    let server=storage::get(&db,id)?;
    if !supported(&server.loader){return Err("Select a Paper, Spigot or Purpur server".into());}
    Ok(server)
}
fn plugins_dir(server:&Server,create:bool)->Result<PathBuf,String>{
    let base=Path::new(&server.folder);
    if base.is_symlink()||!base.is_dir(){return Err("Unsafe server directory".into());}
    let folder=base.join("plugins");
    if folder.is_symlink(){return Err("The plugins directory cannot be a symlink".into());}
    if create {fs::create_dir_all(&folder).map_err(|e|e.to_string())?;}
    if folder.exists()&&!folder.is_dir(){return Err("Invalid plugins directory".into());}
    Ok(folder)
}
fn read_managed(state:&AppState,server_id:&str)->Result<Vec<Managed>,String>{
    let db=state.db.lock().map_err(|_|"Database locked".to_string())?;
    let mut query=db.prepare("SELECT project_id,version_id,version_number,filename,sha512 FROM managed_plugins WHERE server_id=?1").map_err(|e|e.to_string())?;
    let rows=query.query_map(params![server_id],|r|Ok(Managed{project_id:r.get(0)?,version_id:r.get(1)?,version_number:r.get(2)?,filename:r.get(3)?,sha512:r.get(4)?})).map_err(|e|e.to_string())?;
    rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
}
fn file_sha512(file:&Path)->Result<String,String>{
    if file.is_symlink()||!file.is_file(){return Err("Plugin file is not regular".into());}
    if fs::metadata(file).map_err(|e|e.to_string())?.len()>MAX_PLUGIN{return Err("Plugin file is too large".into());}
    let mut input=fs::File::open(file).map_err(|e|e.to_string())?;
    let mut digest=Sha512::new();let mut buf=[0u8;65536];
    loop {let n=input.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break;}digest.update(&buf[..n]);}
    Ok(format!("{:x}",digest.finalize()))
}
fn ensure_stopped(state:&AppState,id:&str)->Result<(),String>{crate::mods::stopped(state,id)}

#[tauri::command]
pub async fn search_plugins(state:State<'_,AppState>,filters:PluginFilters)->Result<PluginSearch,String>{
    if filters.query.len()>100||filters.offset>480{return Err("Plugin search limit exceeded".into());}
    let sort=filters.sort.as_str();
    if !["downloads","relevance","follows","newest","updated"].contains(&sort){return Err("Unsupported sorting".into());}
    let mut facets=vec![vec!["all_project_types:plugin".to_string()]];
    if let Some(v)=filters.game_version.filter(|s|!s.is_empty()){
        if !valid_game(&v){return Err("Invalid Minecraft version".into());}
        facets.push(vec![format!("versions:{v}")]);
    }
    if let Some(loader)=filters.loader.filter(|s|!s.is_empty()){
        if !supported(&loader){return Err("Invalid plugin platform".into());}
        facets.push(loader_options(&loader).iter().map(|s|format!("categories:{s}")).collect());
    }
    if let Some(category)=filters.category.filter(|s|!s.is_empty()){
        if !PLUGIN_CATEGORIES.contains(&category.as_str()){return Err("Unsupported plugin category".into());}
        facets.push(vec![format!("categories:{category}")]);
    }
    let mut params=vec![("facets",serde_json::to_string(&facets).map_err(|e|e.to_string())?),
        ("index",sort.into()),("offset",filters.offset.to_string()),("limit","24".into())];
    if !filters.query.trim().is_empty(){params.push(("query",filters.query.trim().to_string()));}
    let result:Hits=api_json(state.http.get(format!("{API}/search")).query(&params).send().await.map_err(|e|e.to_string())?).await?;
    Ok(PluginSearch{hits:result.hits,total_hits:result.total_hits})
}
#[tauri::command]
pub async fn list_plugin_versions(state:State<'_,AppState>,project_id:String,game_version:Option<String>,loader:Option<String>)->Result<Vec<PluginVersion>,String>{
    if !valid_id(&project_id){return Err("Invalid plugin project ID".into());}
    if loader.as_deref().is_some_and(|l|!supported(l)){return Err("Unsupported plugin platform".into());}
    let mut params=Vec::<(&str,String)>::new();
    if let Some(v)=game_version.filter(|v|!v.is_empty()){
        if !valid_game(&v){return Err("Invalid Minecraft version".into());}
        params.push(("game_versions",serde_json::json!([v]).to_string()));
    }
    let result:Vec<PluginVersion>=api_json(state.http.get(format!("{API}/project/{project_id}/version")).query(&params).send().await.map_err(|e|e.to_string())?).await?;
    Ok(result.into_iter().filter(|v|v.project_id.as_deref()==Some(project_id.as_str())&&
        loader.as_deref().map_or(true,|l|v.loaders.iter().any(|x|loader_options(l).contains(&x.as_str())))).take(80).collect())
}
fn plan_fingerprint(server:&Server,v:&PluginVersion,file:&PluginFile,hash:&str,existing:Option<&Managed>,old_digest:Option<&str>)->String{
    let mut h=Sha256::new();
    for part in [server.id.as_str(),server.game_version.as_str(),server.loader.as_str(),v.id.as_str(),file.filename.as_str(),hash,
        existing.map_or("",|x|x.version_id.as_str()),existing.map_or("",|x|x.filename.as_str()),old_digest.unwrap_or("")]{
        h.update((part.len() as u64).to_be_bytes());h.update(part.as_bytes());
    }
    format!("{:x}",h.finalize())
}
async fn prepare_plan(state:&AppState,server_id:&str,version_id:&str)->Result<(PluginPlan,PluginFile,String,Option<Managed>),String>{
    let s=server(state,server_id)?;
    let v=get_version(&state.http,version_id).await?;
    if !compatible(&s,&v){return Err(format!("Plugin version is not compatible with {} / {}",s.game_version,s.loader));}
    let project_id=v.project_id.as_deref().ok_or("Missing project ID")?;
    get_project(&state.http,project_id).await?;
    let (file,hash)=choose_file(&v)?;
    let folder=plugins_dir(&s,false)?;
    let managed=read_managed(state,server_id)?.into_iter().find(|m|m.project_id==project_id);
    let previous_path=managed.as_ref().map(|m|folder.join(&m.filename));
    let mut old_digest=None;
    let mut previous_filename=None;
    let mut previous_version=None;
    let mut operation="install".to_string();
    if let Some(old)=&managed {
        let path=previous_path.as_ref().ok_or("Invalid installed plugin")?;
        if path.is_symlink(){return Err("Existing plugin is a symlink".into());}
        if !path.is_file(){return Err("Managed plugin JAR is missing. Restore or remove its metadata first".into());}
        if path.exists(){
            let digest=file_sha512(path)?;
            if digest!=old.sha512{return Err("Existing managed plugin changed on disk. Back it up or restore it before updating".into());}
            old_digest=Some(digest);
            previous_filename=Some(old.filename.clone());previous_version=Some(old.version_number.clone());
            operation=if old.version_id==v.id{"already_installed"}else{"update"}.into();
        }
    }
    let destination=folder.join(&file.filename);
    if destination.is_symlink(){return Err("Target plugin is a symlink".into());}
    if destination.exists()&&previous_filename.as_deref()!=Some(file.filename.as_str()) {
        return Err(format!("A different plugin already owns {}. Rename or back it up first.",file.filename));
    }
    let dependencies=v.dependencies.iter().filter(|d|d.dependency_type=="required").map(|d|d.project_id.clone().or(d.version_id.clone()).unwrap_or("unknown".into())).collect::<Vec<_>>();
    let mut warnings=vec!["Plugin compatibility is based on published metadata; back up the server before installing.".into()];
    if !dependencies.is_empty(){warnings.push("Required dependencies are NOT installed automatically. Check the list before restarting.".into());}
    if operation=="update"{warnings.push("The old managed JAR is retained as a .mobs-previous-* file for manual recovery.".into());}
    let fingerprint=plan_fingerprint(&s,&v,&file,&hash,managed.as_ref(),old_digest.as_deref());
    Ok((PluginPlan{server_id:server_id.into(),project_id:project_id.into(),version_id:version_id.into(),version_number:v.version_number,
        filename:file.filename.clone(),operation,previous_filename,previous_version,dependencies,warnings,fingerprint},file,hash,managed))
}
#[tauri::command]
pub async fn resolve_plugin_install(state:State<'_,AppState>,server_id:String,version_id:String)->Result<PluginPlan,String>{
    let (plan,_,_,_)=prepare_plan(&state,&server_id,&version_id).await?;Ok(plan)
}
async fn download(http:&reqwest::Client,url:&str,target:&Path,checksum:&str)->Result<(),String>{
    let parsed=cdn(url)?;
    // A separate no-redirect client prevents following redirects to an untrusted file host.
    let client=reqwest::Client::builder().timeout(Duration::from_secs(90))
        .redirect(reqwest::redirect::Policy::none()).user_agent("MOBS/0.8.0-rc.4").build().map_err(|e|e.to_string())?;
    let _=http; // Metadata is fetched through the shared Modrinth client.
    let response=client.get(parsed).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;
    if response.content_length().is_some_and(|n|n>MAX_PLUGIN){return Err("Plugin download too large".into());}
    let mut output=File::create(target).await.map_err(|e|e.to_string())?;
    let mut stream=response.bytes_stream();let mut size=0u64;let mut digest=Sha512::new();
    while let Some(part)=stream.next().await{
        let part=part.map_err(|e|e.to_string())?;size+=part.len() as u64;
        if size>MAX_PLUGIN{return Err("Plugin download exceeds 100 MB".into());}
        digest.update(&part);output.write_all(&part).await.map_err(|e|e.to_string())?;
    }
    output.flush().await.map_err(|e|e.to_string())?;drop(output);
    if format!("{:x}",digest.finalize())!=checksum {return Err("Downloaded plugin SHA-512 mismatch".into());}
    // Minecraft Bukkit plugins are ZIP/JAR containers, not arbitrary executable blobs.
    let mut header=[0u8;4];
    fs::File::open(target).and_then(|mut f|f.read_exact(&mut header)).map_err(|e|e.to_string())?;
    if header!=[b'P',b'K',3,4]{return Err("Downloaded file is not a valid JAR archive".into());}
    let jar=fs::File::open(target).map_err(|e|e.to_string())?;
    let archive=zip::ZipArchive::new(jar).map_err(|e|format!("Invalid plugin ZIP/JAR: {e}"))?;
    if archive.len()>20_000 {return Err("Plugin JAR has too many entries".into());}
    let mut has_plugin_yaml=false;
    for entry in archive.file_names() {
        let entry=entry.map_err(|e|format!("Invalid plugin archive entry name: {e}"))?;
        has_plugin_yaml|=matches!(entry.as_ref(),"plugin.yml"|"paper-plugin.yml");
    }
    if !has_plugin_yaml{return Err("JAR has no Bukkit/Paper plugin descriptor".into());}
    Ok(())
}
#[tauri::command]
pub async fn install_plugin(state:State<'_,AppState>,server_id:String,version_id:String,confirmed_fingerprint:String)->Result<String,String>{
    let _guard=state.backup_lock.lock().await;
    ensure_stopped(&state,&server_id)?;
    let (plan,file,hash,_)=prepare_plan(&state,&server_id,&version_id).await?;
    if plan.fingerprint!=confirmed_fingerprint{return Err("Plugin plan changed. Review before installing.".into());}
    if plan.operation=="already_installed"{return Err("That plugin version is already installed".into());}
    let s=server(&state,&server_id)?;
    let folder=plugins_dir(&s,true)?;
    let temp=folder.join(format!(".mobs-plugin-{}.part",uuid::Uuid::new_v4()));
    let result:Result<String,String>=async{
        download(&state.http,&file.url,&temp,&hash).await?;
        // Hold process lock across the filesystem commit to prevent MOBS launching during update.
        let mut running=state.processes.lock().map_err(|_|"Process lock failed".to_string())?;
        if let Some(child)=running.get_mut(&server_id){
            if child.try_wait().map_err(|e|e.to_string())?.is_none(){return Err("Stop the server before committing plugins".into());}
        }
        // Re-check local state and content after network download.
        let previous=read_managed(&state,&server_id)?.into_iter().find(|p|p.project_id==plan.project_id);
        if previous.as_ref().map(|p|p.filename.as_str())!=plan.previous_filename.as_deref() && plan.previous_filename.is_some(){
            return Err("Installed plugin changed while downloading".into());
        }
        if plan.operation=="install"&&previous.is_some(){return Err("Plugin was installed in another operation".into());}
        if plan.operation=="update"&&previous.is_none(){return Err("Plugin installation disappeared".into());}
        let old=previous.as_ref().map(|p|folder.join(&p.filename));
        if let (Some(existing),Some(path))=(&previous,&old){
            if file_sha512(path)?!=existing.sha512{return Err("Existing plugin modified before update".into());}
        }
        let target=folder.join(&file.filename);
        if target.is_symlink()||target.exists()&&old.as_deref()!=Some(target.as_path()) {return Err("Plugin filename conflict during install".into());}
        let backup=old.as_ref().map(|p|folder.join(format!("{}.mobs-previous-{}",p.file_name().unwrap_or_default().to_string_lossy(),uuid::Uuid::new_v4())));
        if let (Some(source),Some(save))=(&old,&backup){fs::rename(source,save).map_err(|e|format!("Could not preserve existing plugin: {e}"))?;}
        if let Err(e)=fs::hard_link(&temp,&target){
            if let (Some(source),Some(save))=(&old,&backup){let _=fs::rename(save,source);}
            return Err(format!("Could not install plugin JAR: {e}"));
        }
        let stored={
            let db=state.db.lock().map_err(|_|"Database lock failed".to_string())?;
            db.execute("INSERT INTO managed_plugins (server_id,project_id,version_id,version_number,filename,sha512) VALUES (?1,?2,?3,?4,?5,?6) ON CONFLICT(server_id,project_id) DO UPDATE SET version_id=excluded.version_id,version_number=excluded.version_number,filename=excluded.filename,sha512=excluded.sha512",
                params![server_id,plan.project_id,plan.version_id,plan.version_number,plan.filename,hash]).map_err(|e|e.to_string())
        };
        if let Err(e)=stored{
            let _=fs::remove_file(&target);
            if let (Some(source),Some(save))=(&old,&backup){let _=fs::rename(save,source);}
            return Err(format!("Plugin database write failed, previous JAR restored: {e}"));
        }
        Ok(plan.filename.clone())
    }.await;
    let _=fs::remove_file(&temp);
    result
}
#[tauri::command]
pub fn list_installed_plugins(state:State<'_,AppState>,server_id:String)->Result<Vec<InstalledPlugin>,String>{
    let s=server(&state,&server_id)?;
    let folder=plugins_dir(&s,false)?;
    if !folder.exists(){return Ok(vec![]);}
    let metadata=read_managed(&state,&server_id)?;
    let mut plugins=Vec::new();
    for entry in fs::read_dir(folder).map_err(|e|e.to_string())?{
        let entry=entry.map_err(|e|e.to_string())?;let path=entry.path();
        if path.is_symlink()||!path.is_file(){continue;}
        let filename=entry.file_name().to_string_lossy().into_owned();
        let enabled=valid_filename(&filename);
        let base=if enabled{filename.as_str()}else if let Some(s)=filename.strip_suffix(".disabled"){s}else{continue};
        if !valid_filename(base){continue;}
        let managed=metadata.iter().find(|p|p.filename==base);
        plugins.push(InstalledPlugin{filename:base.into(),enabled,managed:managed.is_some(),
            project_id:managed.map(|x|x.project_id.clone()),version_id:managed.map(|x|x.version_id.clone()),
            version_number:managed.map(|x|x.version_number.clone())});
    }
    plugins.sort_by(|a,b|a.filename.to_ascii_lowercase().cmp(&b.filename.to_ascii_lowercase()));
    Ok(plugins)
}
fn modify_plugin(state:&AppState,server_id:&str,filename:&str,action:&str)->Result<(),String>{
    let _guard=state.backup_lock.try_lock().map_err(|_|"Another file operation is running".to_string())?;
    if !valid_filename(filename){return Err("Invalid plugin filename".into());}
    ensure_stopped(state,server_id)?;
    let s=server(state,server_id)?;let folder=plugins_dir(&s,false)?;
    let enabled=folder.join(filename);let disabled=folder.join(format!("{filename}.disabled"));
    let (source,target)=match action{
        "disable"=>(enabled,disabled),"enable"=>(disabled,enabled),
        "remove"=>{
            let source=if enabled.exists(){enabled}else{disabled};
            (source,folder.join(format!("{filename}.mobs-removed-{}",uuid::Uuid::new_v4())))
        },_=>return Err("Unsupported plugin operation".into()),
    };
    if source.is_symlink()||!source.is_file()||target.is_symlink()||target.exists(){return Err("Plugin file missing or destination exists".into());}
    // Hard-linking first rejects an existing destination on all supported platforms.
    fs::hard_link(&source,&target).map_err(|e|e.to_string())?;
    if let Err(e)=fs::remove_file(&source){let _=fs::remove_file(&target);return Err(e.to_string());}
    if action=="remove"{
        let stored=state.db.lock().map_err(|_|"Database lock failed".to_string()).and_then(|db|{
            db.execute("DELETE FROM managed_plugins WHERE server_id=?1 AND filename=?2",params![server_id,filename]).map_err(|e|e.to_string())
        });
        if let Err(e)=stored{
            // The removed file is recoverable even if the metadata update fails.
            if fs::hard_link(&target,&source).is_ok(){let _=fs::remove_file(&target);}
            return Err(format!("Plugin metadata update failed; attempted restore: {e}"));
        }
    }
    Ok(())
}
#[tauri::command]
pub fn manage_plugin(state:State<'_,AppState>,server_id:String,filename:String,action:String)->Result<(),String>{
    modify_plugin(&state,&server_id,&filename,&action)
}
#[tauri::command]
pub async fn check_plugin_updates(state:State<'_,AppState>,server_id:String)->Result<Vec<PluginUpdate>,String>{
    let s=server(&state,&server_id)?;
    let folder=plugins_dir(&s,false)?;
    let mut updates=Vec::new();
    for record in read_managed(&state,&server_id)?.into_iter().take(30){
        if !folder.join(&record.filename).is_file()||!valid_id(&record.project_id){continue;}
        let params=[("game_versions",serde_json::json!([s.game_version]).to_string())];
        let response=state.http.get(format!("{API}/project/{}/version",record.project_id)).query(&params).send().await.map_err(|e|e.to_string())?;
        let versions:Vec<PluginVersion>=api_json(response).await?;
        if let Some(best)=versions.into_iter().filter(|v|compatible(&s,v)&&v.project_id.as_deref()==Some(record.project_id.as_str())).filter(|v|v.version_type=="release").next(){
            if best.id!=record.version_id{updates.push(PluginUpdate{project_id:record.project_id,filename:record.filename,current_version:record.version_number,
                available_version:best.version_number,version_id:best.id});}
        }
    }
    Ok(updates)
}

#[cfg(test)] mod tests{
    use super::*;
    #[test] fn plugin_filenames(){for name in ["../bad.jar","bad.zip","a\\b.jar","../plugins/x.jar","unsafe.jar.disabled"]{assert!(!valid_filename(name));}assert!(valid_filename("LuckPerms-Bukkit-5.4.jar"));}
    #[test] fn platform_mapping(){assert_eq!(loader_options("spigot"),["spigot","bukkit"]);assert!(loader_options("purpur").contains(&"paper"));assert!(!supported("fabric"));}
    #[test] fn only_official_cdn(){assert!(cdn("https://cdn.modrinth.com/data/demo/plugin.jar").is_ok());assert!(cdn("https://example.com/a.jar").is_err());assert!(cdn("http://cdn.modrinth.com/file.jar").is_err());}
    #[test] fn version_ids(){assert!(valid_id("A02BC8"));assert!(!valid_id("../plugin"));}
}
