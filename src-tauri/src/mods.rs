//! Modrinth discovery and conservative, review-before-install dependency resolution.
use crate::{model::Server,storage,AppState};
use futures_util::StreamExt;
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha512};
use std::{collections::{HashMap,HashSet,VecDeque},fs,io::Read,path::Path};
use tauri::State;
use tokio::{fs::File,io::AsyncWriteExt};

const API:&str="https://api.modrinth.com/v2";
const MAX_FILE:u64=100_000_000;
const MAX_DEPS:usize=40;

#[derive(Serialize,Deserialize)] pub struct ModHit {
    pub project_id:String,pub title:String,pub description:String,pub icon_url:Option<String>,
    #[serde(default)] pub categories:Vec<String>,#[serde(default)] pub downloads:u64,
    #[serde(default)] pub follows:u64,
}
#[derive(Deserialize)] struct Hits { hits:Vec<ModHit>, #[serde(default)] total_hits:u64 }
#[derive(Deserialize,Default)] #[serde(default)] pub struct SearchFilters {
    pub query:String,pub game_version:Option<String>,pub loader:Option<String>,pub category:Option<String>,
    pub environment:Option<String>,pub sort:Option<String>,pub offset:u32,
}
#[derive(Serialize)] pub struct SearchResults {pub hits:Vec<ModHit>,pub total_hits:u64}
#[derive(Serialize,Deserialize,Clone)] pub struct ModFile {
    pub url:String,pub filename:String,pub primary:Option<bool>,
    #[serde(default)] pub hashes:HashMap<String,String>,
}
#[derive(Serialize,Deserialize,Clone)] pub struct ModDependency {
    pub version_id:Option<String>,pub project_id:Option<String>,pub dependency_type:String,
}
#[derive(Serialize,Deserialize,Clone)] pub struct ModVersion {
    pub id:String,pub project_id:Option<String>,pub version_number:String,pub files:Vec<ModFile>,
    #[serde(default)] pub dependencies:Vec<ModDependency>,pub game_versions:Vec<String>,pub loaders:Vec<String>,
    #[serde(default)] pub version_type:Option<String>,
}
#[derive(Serialize,Clone)] pub struct PlannedMod {
    pub project_id:String,pub version_id:String,pub title:String,pub version_number:String,
    pub filename:String,pub required_by:String,pub already_installed:bool,
}
#[derive(Serialize)] pub struct ModPlan {
    pub server_id:String,pub game_version:String,pub loader:String,
    pub mods:Vec<PlannedMod>,pub warnings:Vec<String>,
}
fn valid_id(s:&str)->bool{!s.is_empty()&&s.len()<=32&&s.chars().all(|c|c.is_ascii_alphanumeric())}
fn valid_version(s:&str)->bool{!s.is_empty()&&s.len()<70&&s.chars().all(|c|c.is_ascii_alphanumeric()||"._-+".contains(c))}
fn valid_mod_filename(s:&str)->bool{
    s.len()>4&&s.len()<=200&&s.ends_with(".jar")&&s.chars().all(|c|c.is_ascii_alphanumeric()||"._-+".contains(c))
}
fn cdn_url(raw:&str)->Result<url::Url,String>{
    let url=url::Url::parse(raw).map_err(|e|e.to_string())?;
    if url.scheme()!="https"||url.host_str()!=Some("cdn.modrinth.com")||url.port().is_some()||!url.username().is_empty()||url.password().is_some(){
        return Err("Only official Modrinth CDN downloads are allowed".into());
    }
    Ok(url)
}
fn primary_file(version:&ModVersion)->Result<ModFile,String>{
    let file=version.files.iter().find(|f|f.primary==Some(true)).or_else(||version.files.first()).ok_or("Mod version has no files")?;
    if !valid_mod_filename(&file.filename) {return Err("Unsafe mod filename".into());}
    cdn_url(&file.url)?;
    let hash=file.hashes.get("sha512").ok_or("Mod version lacks SHA-512 verification")?;
    if hash.len()!=128||!hash.chars().all(|c|c.is_ascii_hexdigit()) {return Err("Invalid SHA-512 hash".into());}
    Ok(file.clone())
}
async fn fetch_version(http:&reqwest::Client,id:&str)->Result<ModVersion,String>{
    if !valid_id(id){return Err("Invalid version identifier".into());}
    http.get(format!("{API}/version/{id}")).send().await.map_err(|e|e.to_string())?
        .error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())
}
async fn project_info(http:&reqwest::Client,id:&str)->Result<(String,String),String>{
    if !valid_id(id){return Err("Invalid project identifier".into());}
    let project:serde_json::Value=http.get(format!("{API}/project/{id}"))
        .send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?
        .json().await.map_err(|e|e.to_string())?;
    if project.get("project_type").and_then(|v|v.as_str())!=Some("mod"){return Err("This project is not a mod".into());}
    let side=project.get("server_side").and_then(|v|v.as_str()).unwrap_or("unknown").to_string();
    let title=project.get("title").and_then(|v|v.as_str()).unwrap_or(id).to_string();
    Ok((title,side))
}
async fn compatible_versions(http:&reqwest::Client,project_id:&str,server:&Server)->Result<Vec<ModVersion>,String>{
    if !valid_id(project_id){return Err("Invalid dependency project ID".into());}
    let list:Vec<ModVersion>=http.get(format!("{API}/project/{project_id}/version"))
        .query(&[("loaders",serde_json::json!([server.loader]).to_string()),
                 ("game_versions",serde_json::json!([server.game_version]).to_string())])
        .send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?
        .json().await.map_err(|e|e.to_string())?;
    Ok(list)
}
#[tauri::command]
pub async fn search_mods(state:State<'_,AppState>,filters:SearchFilters)->Result<SearchResults,String>{
    if filters.query.len()>100 {return Err("Search is limited to 100 characters".into());}
    let mut facets=vec![vec!["project_type:mod".to_string()]];
    if let Some(v)=filters.game_version.filter(|v|!v.is_empty()) {
        if !valid_version(&v){return Err("Invalid Minecraft version".into());}
        facets.push(vec![format!("versions:{v}")]);
    }
    if let Some(loader)=filters.loader.filter(|v|!v.is_empty()) {
        if !["fabric","forge","neoforge","quilt"].contains(&loader.as_str()){return Err("Invalid loader".into());}
        facets.push(vec![format!("categories:{loader}")]);
    }
    if let Some(cat)=filters.category.filter(|v|!v.is_empty()) {
        if !["adventure","cursed","decoration","economy","equipment","food","game-mechanics","library","magic","management","minigame","mobs","optimization","social","storage","technology","transportation","utility","worldgen"].contains(&cat.as_str()){
            return Err("Unsupported category".into());
        }
        facets.push(vec![format!("categories:{cat}")]);
    }
    if let Some(side)=filters.environment.filter(|v|!v.is_empty()) {
        if !["server_only","client_and_server","server_only_client_optional","client_or_server","dedicated_server_only","client_only","client_only_server_optional","singleplayer_only","client_or_server_prefers_both","unknown"].contains(&side.as_str()){
            return Err("Unsupported environment".into());
        }
        facets.push(vec![format!("environment:{side}")]);
    }
    let sort=filters.sort.as_deref().unwrap_or("downloads");
    if !["relevance","downloads","follows","newest","updated"].contains(&sort){return Err("Unsupported sort order".into());}
    if filters.offset>500 {return Err("Result offset too large".into());}
    let mut params=vec![
        ("index",sort.to_string()),
        ("facets",serde_json::to_string(&facets).map_err(|e|e.to_string())?),
        ("offset",filters.offset.to_string()),("limit","24".to_string()),
    ];
    if !filters.query.trim().is_empty(){params.push(("query",filters.query.trim().to_string()));}
    let response:Hits=state.http.get(format!("{API}/search"))
        .query(&params).send().await.map_err(|e|e.to_string())?
        .error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
    Ok(SearchResults{hits:response.hits,total_hits:response.total_hits})
}
#[tauri::command]
pub async fn list_mod_versions(state:State<'_,AppState>,project_id:String,game_version:Option<String>,loader:Option<String>)->Result<Vec<ModVersion>,String>{
    if !valid_id(&project_id){return Err("Invalid project ID".into());}
    let mut params:Vec<(&str,String)>=Vec::new();
    if let Some(v)=game_version.filter(|v|!v.is_empty()){
        if !valid_version(&v){return Err("Invalid game version".into());}
        params.push(("game_versions",serde_json::json!([v]).to_string()));
    }
    if let Some(l)=loader.filter(|v|!v.is_empty()){
        if !["fabric","forge","neoforge","quilt"].contains(&l.as_str()){return Err("Invalid loader".into());}
        params.push(("loaders",serde_json::json!([l]).to_string()));
    }
    let values:Vec<ModVersion>=state.http.get(format!("{API}/project/{project_id}/version"))
        .query(&params).send().await.map_err(|e|e.to_string())?
        .error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
    Ok(values.into_iter().take(60).collect())
}

/// Compare already installed mods to signed metadata rather than assuming a filename means a match.
fn matches_existing(server:&Server,file:&ModFile)->Result<bool,String>{
    let directory=Path::new(&server.folder).join("mods");
    if directory.is_symlink(){return Err("Mod folder is a symbolic link".into());}
    let path=directory.join(&file.filename);
    if !path.exists()&&!path.is_symlink(){return Ok(false);}
    if path.is_symlink()||!path.is_file(){return Err(format!("Unsafe existing mod path: {}",file.filename));}
    let size=fs::metadata(&path).map_err(|e|e.to_string())?.len();
    if size>MAX_FILE{return Err(format!("Existing mod file is too large: {}",file.filename));}
    let expected=file.hashes.get("sha512").ok_or("SHA-512 is required")?;
    let mut input=fs::File::open(&path).map_err(|e|e.to_string())?;
    let mut digest=Sha512::new();let mut bytes=[0u8;65536];
    loop{let n=input.read(&mut bytes).map_err(|e|e.to_string())?;if n==0{break;}digest.update(&bytes[..n]);}
    if format!("{:x}",digest.finalize())!=expected.to_ascii_lowercase(){
        return Err(format!("A different mod already uses {}. Back it up or remove it first.",file.filename));
    }
    Ok(true)
}

// The resolver never silently installs optional dependencies or selects a different loader.
async fn resolve_plan(http:&reqwest::Client,server:&Server,root_version:&str)->Result<(ModPlan,Vec<ModFile>),String>{
    let mut pending=VecDeque::new();pending.push_back((root_version.to_string(),"Selected mod".to_string()));
    let mut seen_versions=HashSet::new();
    let mut versions_by_project=HashMap::<String,String>::new();
    let mut conflicts=HashSet::<String>::new();
    let mut mods=Vec::<PlannedMod>::new();let mut files=Vec::new();let mut warnings=Vec::new();
    while let Some((id,required_by))=pending.pop_front(){
        if !seen_versions.insert(id.clone()){continue;}
        if seen_versions.len()>MAX_DEPS{return Err("Dependency graph exceeds the safe limit".into());}
        let v=fetch_version(http,&id).await?;
        if !v.loaders.contains(&server.loader)||!v.game_versions.contains(&server.game_version){
            return Err(format!("{} is not compatible with {}/{}",v.version_number,server.game_version,server.loader));
        }
        let pid=v.project_id.as_deref().ok_or("Dependency has no project ID")?;
        if !valid_id(pid){return Err("Invalid dependency project ID".into());}
        if conflicts.contains(pid){return Err(format!("Incompatible dependency in selection: {pid}"));}
        if let Some(existing)=versions_by_project.get(pid){
            if existing!=&v.id {return Err(format!("Conflicting versions for project {pid}"));}
            continue;
        }
        let (title,side)=project_info(http,pid).await?;
        if side!="required"&&side!="optional" {return Err(format!("Server-side compatibility of {title} is not confirmed"));}
        let file=primary_file(&v)?;
        let already_installed=matches_existing(server,&file)?;
        for dep in &v.dependencies{
            match dep.dependency_type.as_str(){
                "required"=>{
                    let dep_id=if let Some(id)=&dep.version_id {
                        if !valid_id(id){return Err(format!("Invalid required version for {title}"));}
                        id.clone()
                    }else if let Some(pid)=&dep.project_id {
                        let mut choices=compatible_versions(http,pid,server).await?;
                        // Prefer official release versions; never assume loader + game alone guarantees interoperability.
                        choices.sort_by_key(|v|if v.version_type.as_deref()==Some("release"){0}else{1});
                        choices.first().ok_or_else(||format!("No compatible version for dependency {pid} of {title}"))?.id.clone()
                    }else{return Err(format!("Unresolvable required dependency of {title}"));};
                    pending.push_back((dep_id,title.clone()));
                },
                "incompatible"=>{
                    if let Some(pid)=&dep.project_id{conflicts.insert(pid.clone());}
                    else {warnings.push(format!("{title}: an incompatible version may be present; inspect existing mods"));}
                },
                "optional"=>warnings.push(format!("{title}: optional dependency not auto-installed ({})",dep.project_id.as_deref().unwrap_or("unknown"))),
                "embedded"=>{},
                _=>warnings.push(format!("{title}: unknown dependency type; review before installing")),
            }
        }
        versions_by_project.insert(pid.to_string(),v.id.clone());
        mods.push(PlannedMod{project_id:pid.to_string(),version_id:v.id,version_number:v.version_number,title,filename:file.filename.clone(),required_by,already_installed});
        files.push(file);
    }
    for mod_item in &mods {if conflicts.contains(&mod_item.project_id){return Err(format!("Known incompatible dependency: {}",mod_item.title));}}
    if mods.is_empty(){return Err("No installable mods".into());}
    let mut names=HashSet::new();
    for item in &mods{if !names.insert(item.filename.to_ascii_lowercase()){return Err("Multiple mods use the same filename".into());}}
    warnings.push("Metadata cannot prove every mod combination works. Make a backup of the server first.".into());
    Ok((ModPlan{server_id:server.id.clone(),game_version:server.game_version.clone(),loader:server.loader.clone(),mods,warnings},files))
}
fn server(state:&AppState,id:&str)->Result<Server,String>{
    storage::get(&*state.db.lock().map_err(|_|"Database locked".to_string())?,id)
}
fn ensure_stopped(state:&AppState,id:&str)->Result<(),String>{
    let mut p=state.processes.lock().map_err(|_|"Process lock failed".to_string())?;
    if let Some(child)=p.get_mut(id){if child.try_wait().map_err(|e|e.to_string())?.is_none(){return Err("Stop the server before editing mods".into());}}
    Ok(())
}
pub async fn verified_download(source:&str,target:&Path,sha512:&str)->Result<(),String>{
    let url=cdn_url(source)?;
    let http=crate::versions::artifact_client(&["cdn.modrinth.com"],std::time::Duration::from_secs(300))?;
    let response=http.get(url).send().await.map_err(|_|"Mod artifact request failed")?;
    if !response.status().is_success(){return Err("Mod artifact response was not successful".into());}
    cdn_url(response.url().as_str())?;
    if response.content_length().is_some_and(|s|s>MAX_FILE){return Err("Download too large".into());}
    let mut output=File::create(target).await.map_err(|e|e.to_string())?;
    let mut stream=response.bytes_stream();let mut hash=Sha512::new();let mut total=0u64;
    while let Some(chunk)=stream.next().await{
        let chunk=chunk.map_err(|e|e.to_string())?;total+=chunk.len() as u64;
        if total>MAX_FILE{return Err("Download exceeds size limit".into());}
        hash.update(&chunk);output.write_all(&chunk).await.map_err(|e|e.to_string())?;
    }
    output.flush().await.map_err(|e|e.to_string())?;drop(output);
    if format!("{:x}",hash.finalize())!=sha512.to_ascii_lowercase(){return Err("SHA-512 mismatch".into());}
    Ok(())
}
pub fn safe_mod_filename(s:&str)->bool{valid_mod_filename(s)}
pub fn stopped(state:&AppState,id:&str)->Result<(),String>{ensure_stopped(state,id)}
pub fn managed_server(state:&AppState,id:&str)->Result<Server,String>{server(state,id)}

/// Install only after the UI has shown every resolved dependency and the user accepted the exact version IDs.
#[tauri::command]
pub async fn resolve_mod_install(state:State<'_,AppState>,server_id:String,version_id:String)->Result<ModPlan,String>{
    let s=server(&state,&server_id)?;
    let (plan,_)=resolve_plan(&state.http,&s,&version_id).await?;
    Ok(plan)
}
#[tauri::command]
pub async fn install_mod(state:State<'_,AppState>,server_id:String,version_id:String,confirmed_version_ids:Vec<String>)->Result<Vec<String>,String>{
    let _file_guard=state.backup_lock.lock().await;
    ensure_stopped(&state,&server_id)?;
    let s=server(&state,&server_id)?;
    let (plan,files)=resolve_plan(&state.http,&s,&version_id).await?;
    let actual:HashSet<_>=plan.mods.iter().map(|m|m.version_id.clone()).collect();
    let confirmed:HashSet<_>=confirmed_version_ids.into_iter().collect();
    if actual!=confirmed||confirmed.len()!=plan.mods.len(){return Err("Dependency plan changed. Review and confirm again".into());}
    if Path::new(&s.folder).is_symlink(){return Err("Unsafe server folder".into());}
    let mods=Path::new(&s.folder).join("mods");
    if mods.is_symlink(){return Err("Mod directory is a symbolic link".into());}
    fs::create_dir_all(&mods).map_err(|e|e.to_string())?;
    for (item,file) in plan.mods.iter().zip(files.iter()){
        if matches_existing(&s,file)? != item.already_installed {
            return Err(format!("Local file changed while preparing installation: {}",item.filename));
        }
    }
    let staging=mods.join(format!(".mobs-download-{}",uuid::Uuid::new_v4()));
    fs::create_dir(&staging).map_err(|e|e.to_string())?;
    let outcome:Result<Vec<String>,String>=async{
        for (index,file) in files.iter().enumerate(){
            if plan.mods[index].already_installed{continue;}
            let hash=file.hashes.get("sha512").ok_or("Missing SHA-512")?;
            verified_download(&file.url,&staging.join(format!("{index}.part")),hash).await?;
        }
        // Hold the process lock during the synchronous commit so a concurrent Start cannot race it.
        let mut processes=state.processes.lock().map_err(|_|"Process lock failed".to_string())?;
        if let Some(child)=processes.get_mut(&server_id){
            if child.try_wait().map_err(|e|e.to_string())?.is_none(){return Err("Stop server before mod commit".into());}
        }
        // Verify all known files before committing any new files, keeping rollback simple.
        for (index,item) in plan.mods.iter().enumerate(){
            if item.already_installed && !matches_existing(&s,&files[index])? {
                return Err(format!("Previously installed mod disappeared: {}",item.filename));
            }
        }
        let mut installed=Vec::<String>::new();
        for (index,item) in plan.mods.iter().enumerate(){
            if item.already_installed{continue;}
            let dest=mods.join(&item.filename);
            // Hard links fail if the destination exists; this is safer than rename, which overwrites on Unix.
            if let Err(e)=fs::hard_link(staging.join(format!("{index}.part")),&dest){
                for file in &installed{let _=fs::remove_file(mods.join(file));}
                return Err(format!("Could not commit mod {}: {e}; restored previous state",item.filename));
            }
            installed.push(item.filename.clone());
        }
        Ok(installed)
    }.await;
    let _=fs::remove_dir_all(staging);
    outcome
}
#[tauri::command]
pub fn list_installed_mods(state:State<'_,AppState>,server_id:String)->Result<Vec<String>,String>{
    let s=server(&state,&server_id)?;let mods=Path::new(&s.folder).join("mods");
    if mods.is_symlink(){return Err("Unsafe mod folder".into());}
    if !mods.exists(){return Ok(Vec::new());}
    Ok(fs::read_dir(mods).map_err(|e|e.to_string())?.filter_map(|entry|{
        let path=entry.ok()?.path();if path.is_symlink()||!path.is_file(){return None;}
        let name=path.file_name()?.to_str()?.to_owned();valid_mod_filename(&name).then_some(name)
    }).collect())
}
#[tauri::command]
pub fn remove_mod(state:State<'_,AppState>,server_id:String,filename:String)->Result<(),String>{
    let _file_guard=state.backup_lock.try_lock().map_err(|_|"File operations busy".to_string())?;
    if !valid_mod_filename(&filename){return Err("Invalid mod filename".into());}
    ensure_stopped(&state,&server_id)?;
    let s=server(&state,&server_id)?;let mods=Path::new(&s.folder).join("mods");
    if mods.is_symlink(){return Err("Unsafe mod folder".into());}
    let p=mods.join(&filename);
    if p.is_symlink()||!p.is_file(){return Err("Mod file not found".into());}
    fs::rename(&p,p.with_extension(format!("jar.removed-{}",uuid::Uuid::new_v4()))).map_err(|e|e.to_string())
}
#[cfg(test)] mod tests{
 use super::*;
 #[test] fn unsafe_file_paths(){for name in ["../bad.jar","mod.zip","a\\b.jar","foo/bar.jar"]{assert!(!valid_mod_filename(name));}assert!(valid_mod_filename("fabric-api-1.0.jar"));}
 #[test] fn valid_ids(){assert!(valid_id("A1B2C3"));assert!(!valid_id("../secret"));}
 #[test] fn official_cdn_only(){assert!(cdn_url("https://cdn.modrinth.com/data/a/file.jar").is_ok());assert!(cdn_url("https://evil.example/file.jar").is_err());}
}
