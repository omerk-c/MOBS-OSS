//! Modrinth modpack discovery and verified .mrpack cache (never a generic URL downloader).
//! Online metadata is untrusted: verify project type, version compatibility, CDN and SHA-512.
use crate::{model::TaskProgress,AppState};
use futures_util::StreamExt;
use serde::{de::DeserializeOwned,Deserialize,Serialize};
use sha2::{Digest,Sha512};
use std::{fs,io::Read,path::{Path,PathBuf},time::Duration};
use tauri::{AppHandle,Emitter,State};
use tokio::{fs::File,io::AsyncWriteExt};
use uuid::Uuid;

const API:&str="https://api.modrinth.com/v2";
const MAX_API:usize=6_000_000;
const MAX_PACK:u64=256_000_000;

#[derive(Deserialize)] struct ProjectInfo {id:String,title:String,project_type:String}
#[derive(Deserialize)] struct ProjectSearch {hits:Vec<PackProject>,total_hits:u64}
#[derive(Deserialize,Serialize)] pub struct PackProject {
    pub project_id:String,pub slug:String,pub title:String,pub description:String,pub icon_url:Option<String>,
    #[serde(default)] pub downloads:u64,#[serde(default)] pub follows:u64,#[serde(default)] pub categories:Vec<String>,
}
#[derive(Serialize)] pub struct PackSearchResults {pub hits:Vec<PackProject>,pub total_hits:u64}
#[derive(Deserialize)] pub struct PackSearchFilters {
    pub query:String,pub game_version:Option<String>,pub loader:Option<String>,
    pub category:Option<String>,pub environment:Option<String>,pub sort:String,pub offset:u32,
}
#[derive(Deserialize)] struct RemoteFile {
    filename:String,url:String,#[serde(default)] primary:bool,#[serde(default)] size:u64,
    hashes:std::collections::HashMap<String,String>,
}
#[derive(Deserialize)] struct ApiVersion {
    id:String,project_id:String,#[serde(default)] name:String,version_number:String,
    #[serde(default)] version_type:String,#[serde(default)] game_versions:Vec<String>,
    #[serde(default)] loaders:Vec<String>,#[serde(default)] files:Vec<RemoteFile>,
}
#[derive(Serialize)] pub struct PackVersionInfo {
    pub id:String,pub name:String,pub version_number:String,pub version_type:String,
    pub compatible:Option<bool>,pub game_versions:Vec<String>,pub loaders:Vec<String>,
}

fn valid_id(s:&str)->bool{!s.is_empty()&&s.len()<=32&&s.bytes().all(|c|c.is_ascii_alphanumeric())}
fn valid_project_key(s:&str)->bool{!s.is_empty()&&s.len()<=80&&s.bytes().all(|c|c.is_ascii_alphanumeric()||c==b'-'||c==b'_')}
fn project_key(raw:&str)->Result<String,String>{
    let input=raw.trim();
    let key=if input.starts_with("https://"){
        let u=url::Url::parse(input).map_err(|_|"Invalid Modrinth project URL")?;
        if !matches!(u.host_str(),Some("modrinth.com"|"www.modrinth.com"))||u.port().is_some()||!u.username().is_empty()||u.password().is_some()||u.query().is_some()||u.fragment().is_some(){return Err("Only Modrinth modpack URLs are supported".into());}
        let parts:Vec<_>=u.path_segments().ok_or("Invalid Modrinth URL")?.filter(|p|!p.is_empty()).collect();
        if parts.len()!=2||parts[0]!="modpack"{return Err("Enter a Modrinth modpack project URL".into());}
        parts[1].to_string()
    }else{input.to_string()};
    if !valid_project_key(&key){return Err("Invalid Modrinth project ID or slug".into());}
    Ok(key)
}
fn cdn_url(raw:&str)->Result<url::Url,String>{
    let u=url::Url::parse(raw).map_err(|_|"Invalid Modrinth CDN URL")?;
    if u.scheme()!="https"||u.host_str()!=Some("cdn.modrinth.com")||u.port().is_some()||!u.username().is_empty()||u.password().is_some(){
        return Err("Modpack download is not from the official Modrinth CDN".into());
    }
    Ok(u)
}
async fn parse_api<T:DeserializeOwned>(response:reqwest::Response)->Result<T,String>{
    let response=response.error_for_status().map_err(|e|format!("Modrinth API: {e}"))?;
    if response.content_length().is_some_and(|n|n>MAX_API as u64){return Err("Modrinth API response too large".into());}
    let bytes=response.bytes().await.map_err(|e|e.to_string())?;
    if bytes.len()>MAX_API{return Err("Modrinth API response too large".into());}
    serde_json::from_slice(&bytes).map_err(|e|format!("Invalid Modrinth API response: {e}"))
}
async fn project(http:&reqwest::Client,key:&str)->Result<ProjectInfo,String>{
    let project:ProjectInfo=parse_api(http.get(format!("{API}/project/{key}")).send().await.map_err(|e|e.to_string())?).await?;
    if project.project_type!="modpack"||!valid_id(&project.id){return Err("Selected Modrinth project is not a modpack".into());}
    Ok(project)
}
async fn version(http:&reqwest::Client,id:&str)->Result<ApiVersion,String>{
    if !valid_id(id){return Err("Invalid Modrinth version ID".into());}
    let v:ApiVersion=parse_api(http.get(format!("{API}/version/{id}")).send().await.map_err(|e|e.to_string())?).await?;
    if v.id!=id||!valid_id(&v.project_id){return Err("Invalid Modrinth version metadata".into());}
    Ok(v)
}
fn compatible(v:&ApiVersion,server:&crate::model::Server)->bool{
    v.game_versions.iter().any(|g|g==&server.game_version)&&v.loaders.iter().any(|l|l==&server.loader)
}
fn archive_file(v:&ApiVersion)->Result<(&RemoteFile,&str),String>{
    let file=v.files.iter().filter(|f|f.filename.ends_with(".mrpack")&&!f.filename.contains('/')&&!f.filename.contains('\\')).find(|f|f.primary)
        .or_else(||v.files.iter().find(|f|f.filename.ends_with(".mrpack")&&!f.filename.contains('/')&&!f.filename.contains('\\')))
        .ok_or("This version contains no .mrpack archive")?;
    cdn_url(&file.url)?;
    if file.size>MAX_PACK{return Err("Modpack archive exceeds safe size limit".into());}
    let sha=file.hashes.get("sha512").ok_or("Modpack archive lacks SHA-512")?;
    if sha.len()!=128||!sha.bytes().all(|c|c.is_ascii_hexdigit()){return Err("Invalid Modpack SHA-512".into());}
    Ok((file,sha.as_str()))
}
fn safe_cache_dir(state:&AppState)->Result<PathBuf,String>{
    let mut current=state.data_dir.clone();
    for sub in [None,Some("cache"),Some("modpacks")] {
        if let Some(sub)=sub{current.push(sub);}
        if current.is_symlink(){return Err("Modpack cache folder cannot be a symlink".into());}
        fs::create_dir_all(&current).map_err(|e|e.to_string())?;
        if current.is_symlink()||!current.is_dir(){return Err("Unsafe modpack cache folder".into());}
    }
    Ok(current)
}
fn cache_path(state:&AppState,id:&str,hash:&str)->Result<PathBuf,String>{
    if !valid_id(id)||hash.len()!=128||!hash.bytes().all(|c|c.is_ascii_hexdigit()){return Err("Invalid modpack cache key".into());}
    Ok(safe_cache_dir(state)?.join(format!("{}-{}.mrpack",id,&hash[..20].to_ascii_lowercase())))
}
fn sha512_file(path:&Path)->Result<String,String>{
    if path.is_symlink()||!path.is_file(){return Err("Unsafe cached modpack file".into());}
    if fs::metadata(path).map_err(|e|e.to_string())?.len()>MAX_PACK{return Err("Cached modpack too large".into());}
    let mut f=fs::File::open(path).map_err(|e|e.to_string())?;
    let mut hash=Sha512::new();let mut buffer=[0u8;65536];
    loop{let n=f.read(&mut buffer).map_err(|e|e.to_string())?;if n==0{break;}hash.update(&buffer[..n]);}
    Ok(format!("{:x}",hash.finalize()))
}
fn report(app:&AppHandle,id:&str,step:&str,received:u64,total:Option<u64>,msg:&str){
    let _=app.emit("mobs:installation",TaskProgress{id:id.to_string(),step:step.to_string(),received,total,message:msg.to_string()});
}
fn prune_cache(folder:&Path,except:&Path){
    let mut entries=Vec::new();
    if let Ok(items)=fs::read_dir(folder){for item in items.flatten(){
        let path=item.path();
        if path==except||path.is_symlink()||path.extension().and_then(|e|e.to_str())!=Some("mrpack")||!path.is_file(){continue;}
        if let Ok(stamp)=item.metadata().and_then(|m|m.modified()){entries.push((stamp,path));}
    }}
    entries.sort_by(|a,b|b.0.cmp(&a.0));
    for (_,path) in entries.into_iter().skip(2){let _=fs::remove_file(path);}
}

fn pack_facets(filters:&PackSearchFilters)->Result<String,String>{
    if filters.query.len()>80||filters.query.chars().any(|c|c.is_control()){
        return Err("Modpack search text is invalid".into());
    }
    if filters.offset>480{return Err("Modpack browsing is limited to the first 500 results".into());}
    if !matches!(filters.sort.as_str(),"relevance"|"downloads"|"follows"|"newest"|"updated"){
        return Err("Unsupported modpack sorting method".into());
    }
    let mut facets=vec![vec!["project_type:modpack".to_string()]];
    if let Some(version)=filters.game_version.as_deref().filter(|s|!s.is_empty()){
        if version.len()>32||!version.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'.'||b==b'-'||b==b'_'){
            return Err("Invalid Minecraft version filter".into());
        }
        facets.push(vec![format!("versions:{version}")]);
    }
    if let Some(loader)=filters.loader.as_deref().filter(|s|!s.is_empty()){
        if !matches!(loader,"fabric"|"forge"|"neoforge"|"quilt"){return Err("Unsupported modpack loader filter".into());}
        facets.push(vec![format!("categories:{loader}")]);
    }
    if let Some(category)=filters.category.as_deref().filter(|s|!s.is_empty()){
        if category.len()>40||!category.bytes().all(|b|b.is_ascii_lowercase()||b==b'-'||b==b'+'){
            return Err("Invalid modpack category filter".into());
        }
        facets.push(vec![format!("categories:{category}")]);
    }
    if let Some(env)=filters.environment.as_deref().filter(|s|!s.is_empty()){
        if !matches!(env,"server_only"|"client_and_server"|"client_only"|"server_only_client_optional"|"client_only_server_optional"|"client_or_server"|"dedicated_server_only"|"unknown"){
            return Err("Invalid modpack environment filter".into());
        }
        facets.push(vec![format!("environment:{env}")]);
    }
    serde_json::to_string(&facets).map_err(|e|e.to_string())
}

#[tauri::command]
pub async fn search_modrinth_packs(state:State<'_,AppState>,filters:PackSearchFilters)->Result<PackSearchResults,String>{
    let facets=pack_facets(&filters)?;
    let offset=filters.offset.to_string();
    let result:ProjectSearch=parse_api(state.http.get(format!("{API}/search"))
        .query(&[("query",filters.query.trim()),("facets",facets.as_str()),("limit","24"),("offset",offset.as_str()),("index",filters.sort.as_str())])
        .send().await.map_err(|e|e.to_string())?).await?;
    Ok(PackSearchResults{total_hits:result.total_hits,hits:result.hits.into_iter().take(24)
        .filter(|h|valid_id(&h.project_id)&&valid_project_key(&h.slug)).collect()})
}

#[tauri::command]
pub async fn list_modrinth_pack_versions(state:State<'_,AppState>,server_id:Option<String>,project_ref:String)->Result<Vec<PackVersionInfo>,String>{
    let server=match server_id.as_deref().filter(|v|!v.is_empty()){
        Some(id)=>Some(crate::mods::managed_server(&state,id)?),
        None=>None,
    };
    let key=project_key(&project_ref)?;
    let p=project(&state.http,&key).await?;
    let mut versions:Vec<ApiVersion>=parse_api(state.http.get(format!("{API}/project/{}/version",p.id))
        .send().await.map_err(|e|e.to_string())?).await?;
    versions.truncate(120);
    Ok(versions.into_iter().filter(|v|valid_id(&v.id)&&v.project_id==p.id&&v.files.iter().any(|f|f.filename.ends_with(".mrpack")))
        .map(|v|PackVersionInfo{id:v.id.clone(),name:if v.name.trim().is_empty(){p.title.clone()}else{v.name.clone()},
            version_number:v.version_number.clone(),version_type:v.version_type.clone(),
            compatible:server.as_ref().map(|s|compatible(&v,s)),
            game_versions:v.game_versions,loaders:v.loaders}).collect())
}

/// Remote preview downloads a hashed .mrpack into an app-owned cache. The caller
/// then performs the same strict local-plan validation before showing confirmation.
pub async fn verified_cached_pack(app:&AppHandle,state:&AppState,server:&crate::model::Server,id:&str)->Result<PathBuf,String>{
    let v=version(&state.http,id).await?;
    let p=project(&state.http,&v.project_id).await?;
    if !compatible(&v,server){return Err(format!("Modpack version is not compatible with Minecraft {} / {}",server.game_version,server.loader));}
    let (file,expected)=archive_file(&v)?;
    let final_path=cache_path(state,id,expected)?;
    if final_path.exists(){
        if sha512_file(&final_path)?.eq_ignore_ascii_case(expected){return Ok(final_path);}
        return Err("Cached modpack checksum mismatch. Remove the damaged cache file and retry".into());
    }
    let task=format!("modpack-preview-{}",Uuid::new_v4());
    report(app,&task,"metadata",0,None,&format!("Modrinth: {}",p.title));
    let folder=final_path.parent().ok_or("Invalid cache folder")?;
    let staging=folder.join(format!(".download-{}.part",Uuid::new_v4()));
    let result:Result<(),String>=async{
        // A separate no-redirect client prevents fetching an unexpected redirect target.
        let client=reqwest::Client::builder().timeout(Duration::from_secs(100))
            .user_agent("MOBS/0.8 (https://github.com/omerk-c/MOBS-OSS)")
            .redirect(reqwest::redirect::Policy::none()).build().map_err(|e|e.to_string())?;
        let response=client.get(cdn_url(&file.url)?).send().await.map_err(|e|e.to_string())?
            .error_for_status().map_err(|e|format!("Modrinth CDN: {e}"))?;
        cdn_url(response.url().as_str())?;
        if response.content_length().is_some_and(|n|n>MAX_PACK){return Err("Modpack download is too large".into());}
        let total=response.content_length().or((file.size>0).then_some(file.size));
        let mut out=File::create(&staging).await.map_err(|e|e.to_string())?;
        let mut received=0u64;let mut hash=Sha512::new();let mut chunks=response.bytes_stream();
        while let Some(chunk)=chunks.next().await{
            let chunk=chunk.map_err(|e|e.to_string())?;
            received=received.checked_add(chunk.len() as u64).ok_or("Modpack size overflow")?;
            if received>MAX_PACK{return Err("Modpack download exceeded size limit".into());}
            hash.update(&chunk);out.write_all(&chunk).await.map_err(|e|e.to_string())?;
            report(app,&task,"download",received,total,&format!("Modrinth modpack: {}",p.title));
        }
        out.flush().await.map_err(|e|e.to_string())?;drop(out);
        if format!("{:x}",hash.finalize())!=expected.to_ascii_lowercase(){return Err("Modpack SHA-512 verification failed".into());}
        if final_path.exists(){return Err("Modpack cache changed during download".into());}
        fs::hard_link(&staging,&final_path).map_err(|e|format!("Cannot safely commit pack cache: {e}"))?;
        fs::remove_file(&staging).map_err(|e|e.to_string())?;
        Ok(())
    }.await;
    if let Err(err)=result{
        let _=fs::remove_file(&staging);
        report(app,&task,"error",0,None,&format!("Modpack download failed: {err}"));
        return Err(err);
    }
    prune_cache(folder,&final_path);
    report(app,&task,"complete",1,Some(1),&format!("Modpack ready for review: {}",p.title));
    Ok(final_path)
}

/// Import requires the exact previously reviewed cache fingerprint; it never
/// accepts a remote URL or an arbitrary filesystem path from the web UI.
pub fn reviewed_cache(state:&AppState,id:&str,fingerprint:&str)->Result<PathBuf,String>{
    if !valid_id(id)||fingerprint.len()!=64||!fingerprint.bytes().all(|c|c.is_ascii_hexdigit()){return Err("Invalid reviewed modpack".into());}
    let folder=safe_cache_dir(state)?;
    let mut matches=Vec::new();
    for entry in fs::read_dir(folder).map_err(|e|e.to_string())?{
        let path=entry.map_err(|e|e.to_string())?.path();
        if path.file_name().and_then(|f|f.to_str()).is_some_and(|f|f.starts_with(&format!("{id}-"))&&f.ends_with(".mrpack")){
            if path.is_symlink()||!path.is_file(){return Err("Unsafe cached modpack".into());}
            matches.push(path);
        }
    }
    if matches.len()!=1{return Err("Reviewed pack cache is unavailable; inspect it again".into());}
    Ok(matches.remove(0))
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn only_modrinth_projects(){
        assert_eq!(project_key("https://modrinth.com/modpack/my-pack").unwrap(),"my-pack");
        assert_eq!(project_key("my-pack").unwrap(),"my-pack");
        for bad in ["http://modrinth.com/modpack/x","https://example.com/modpack/x","https://modrinth.com/project/x","https://modrinth.com/modpack/x?bad=1","../pack"]{assert!(project_key(bad).is_err());}
    }
    #[test] fn pack_search_facet_validation(){
        let filters=PackSearchFilters{query:"".into(),game_version:Some("1.21.1".into()),
            loader:Some("fabric".into()),category:Some("adventure".into()),environment:None,
            sort:"downloads".into(),offset:0};
        let facets=pack_facets(&filters).unwrap();
        assert!(facets.contains("project_type:modpack")&&facets.contains("versions:1.21.1")&&facets.contains("categories:fabric")&&facets.contains("categories:adventure"));
        assert!(pack_facets(&PackSearchFilters{offset:1000,..filters}).is_err());
    }
    #[test] fn restrict_pack_sources(){
        assert!(cdn_url("https://cdn.modrinth.com/data/xxx/a.mrpack").is_ok());
        for bad in ["https://cdn.modrinth.com.evil.test/a.mrpack","https://user@cdn.modrinth.com/a.mrpack","http://cdn.modrinth.com/a.mrpack"]{assert!(cdn_url(bad).is_err());}
    }
}
