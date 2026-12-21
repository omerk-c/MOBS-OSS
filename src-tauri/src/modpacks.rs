//! Restrictive .mrpack server importer. Does not execute scripts or overwrite user files.
use crate::{mods,modpack_online,model::TaskProgress,AppState};
use serde::{Deserialize,Serialize};
use sha2::{Digest,Sha256};
use std::{collections::{BTreeMap,HashMap,HashSet},fs,io::{Read,Write},path::{Path,PathBuf}};
use tauri::{AppHandle,Emitter,State};
use uuid::Uuid;
use zip::ZipArchive;

const MAX_ARCHIVE:u64=256_000_000;
const MAX_UNPACKED:u64=200_000_000;
#[derive(Deserialize)] struct PackIndex {
    #[serde(rename="formatVersion")] format_version:u32,
    game:String,name:String,
    #[serde(rename="versionId")] version_id:String,
    #[serde(default)] files:Vec<PackFile>,
    #[serde(default)] dependencies:HashMap<String,String>,
}
#[derive(Deserialize)] struct PackFile {
    path:String, hashes:HashMap<String,String>, downloads:Vec<String>,
    env:Option<PackEnv>,
}
#[derive(Deserialize)] struct PackEnv {server:Option<String>}
#[derive(Serialize)] pub struct PackPreview {
    pub name:String,pub version_id:String,pub server_id:String,pub fingerprint:String,
    pub files:Vec<String>,pub config_files:Vec<String>,pub skipped:Vec<String>,pub optional_files:Vec<String>,
    pub conflicts:Vec<String>,
}
struct Download {name:String,url:String,sha512:String}
struct Override {archive_entry:String,dest:String}
fn safe_path(path:&str)->bool{
    path.len()<260&&!path.is_empty()&&!path.starts_with('/')&&!path.contains('\\')&&!path.contains(':')&&
    path.split('/').all(|s|!s.is_empty()&&s!="."&&s!=".."&&s.chars().all(|c|c.is_ascii_alphanumeric()||"._-+".contains(c)))
}
fn config_target(path:&str)->Option<String>{
    let rest=path.strip_prefix("server-overrides/").or_else(||path.strip_prefix("overrides/"))?;
    if !safe_path(rest){return None;}
    let (folder,_) =rest.split_once('/')?;
    if folder!="config"&&folder!="defaultconfigs"{return None;}
    let suffix=rest.rsplit('.').next()?.to_ascii_lowercase();
    if !["json","json5","toml","cfg","properties","yml","yaml","txt","conf"].contains(&suffix.as_str()) {return None;}
    Some(rest.to_string())
}
fn sha256_archive(path:&Path)->Result<String,String>{
    let mut input=fs::File::open(path).map_err(|e|e.to_string())?;
    let mut hash=Sha256::new();let mut buf=[0u8;65536];
    loop{let n=input.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break;}hash.update(&buf[..n]);}
    Ok(format!("{:x}",hash.finalize()))
}
fn validate_archive(path:&Path)->Result<(PackIndex,Vec<Override>,Vec<String>),String>{
    if path.extension().and_then(|e|e.to_str())!=Some("mrpack") {return Err("Select a .mrpack file".into());}
    if path.is_symlink()||!path.is_file() {return Err("Modpack is not a regular file".into());}
    if fs::metadata(path).map_err(|e|e.to_string())?.len()>MAX_ARCHIVE {return Err("Modpack archive is too large".into());}
    let file=fs::File::open(path).map_err(|e|e.to_string())?;
    let mut zip=ZipArchive::new(file).map_err(|e|format!("Invalid modpack ZIP: {e}"))?;
    if zip.len()>1000{return Err("Modpack contains too many entries".into());}
    let mut seen=HashSet::new();let mut bytes=0u64;
    let mut overrides=BTreeMap::<String,String>::new();let mut skipped=Vec::new();
    for i in 0..zip.len(){
        let entry=zip.by_index(i).map_err(|e|e.to_string())?;
        let raw_name=entry.name().map_err(|e|e.to_string())?;let raw=raw_name.as_ref();let name=raw.trim_end_matches('/');
        if !safe_path(name){return Err(format!("Unsafe archive path: {raw}"));}
        if !seen.insert(raw.to_string()){return Err("Duplicate ZIP entry".into());}
        if let Some(mode)=entry.unix_mode(){
            if mode&0o170000==0o120000{return Err("Symbolic links in modpacks are forbidden".into());}
        }
        bytes=bytes.checked_add(entry.size()).ok_or("Archive size overflow")?;
        if bytes>MAX_UNPACKED{return Err("Modpack exceeds extraction size limit".into());}
        if entry.is_dir(){continue;}
        if raw=="modrinth.index.json"{if entry.size()>4_000_000{return Err("Index file too large".into());}continue;}
        if let Some(dest)=config_target(raw){
            if entry.size()>1_000_000{return Err("Configuration file exceeds limit".into());}
            // server-overrides takes precedence over overrides.
            let priority=raw.starts_with("server-overrides/");
            if priority||!overrides.contains_key(&dest){overrides.insert(dest,raw.to_string());}
        }else if !raw.starts_with("client-overrides/") {skipped.push(format!("Override not imported: {raw}"));}
    }
    let mut index=zip.by_name("modrinth.index.json").map_err(|_|"Modrinth index is missing")?;
    let mut content=String::new();index.read_to_string(&mut content).map_err(|e|e.to_string())?;
    let pack:PackIndex=serde_json::from_str(&content).map_err(|e|format!("Invalid Modrinth index: {e}"))?;
    if pack.format_version!=1||pack.game!="minecraft"{return Err("Unsupported modpack format or game".into());}
    if pack.version_id.len()>120 || pack.name.trim().is_empty()||pack.name.len()>180{return Err("Invalid pack title".into());}
    if pack.files.len()>100{return Err("Modpack file count exceeds safe limit".into());}
    let cfgs=overrides.into_iter().map(|(dest,archive_entry)|Override{dest,archive_entry}).collect();
    Ok((pack,cfgs,skipped))
}
fn plan_pack(path:&Path,server:&crate::model::Server, selected_optional:&[String])->Result<(PackPreview,Vec<Download>,Vec<Override>),String>{
    let (pack,overrides,mut skipped)=validate_archive(path)?;
    if pack.dependencies.get("minecraft")!=Some(&server.game_version){return Err(format!("Minecraft version mismatch; server requires {}",server.game_version));}
    let expected=match server.loader.as_str(){
        "fabric"=>"fabric-loader","forge"=>"forge","neoforge"=>"neoforge","quilt"=>"quilt-loader",
        _=>return Err("Unsupported modpack loader".into()),
    };
    if pack.dependencies.get(expected)!=Some(&server.loader_version){return Err(format!("Modpack requires {} {}, but this server uses {}. Choose a server with the matching loader build.",expected,pack.dependencies.get(expected).map(String::as_str).unwrap_or("(missing)"),server.loader_version));}
    for other in ["fabric-loader","forge","neoforge","quilt-loader"]{
        if other!=expected && pack.dependencies.contains_key(other){return Err(format!("Modpack also requires a different loader: {other}"));}
    }
    let mut downloads=Vec::new();let mut paths=HashSet::new();let mut optional_files=Vec::new();
    for item in pack.files {
        if !safe_path(&item.path){return Err("Unsafe download path in modpack".into());}
        let server_env=item.env.as_ref().and_then(|e|e.server.as_deref()).unwrap_or("required");
        if server_env=="unsupported" {
            skipped.push(format!("Client-only file skipped: {}",item.path));continue;
        }
        if server_env!="required"&&server_env!="optional"{return Err("Unknown modpack environment value".into());}
        if server_env=="optional"{
            if item.path.strip_prefix("mods/").is_none_or(|name|!mods::safe_mod_filename(name)){
                skipped.push(format!("Unsupported optional file skipped: {}",item.path));
                continue;
            }
            if optional_files.contains(&item.path){return Err("Duplicate optional file path".into());}
            optional_files.push(item.path.clone());
            if !selected_optional.contains(&item.path){continue;}
        }
        let Some(filename)=item.path.strip_prefix("mods/") else {return Err(format!("Required non-mod file cannot be installed safely: {}",item.path));};
        if !mods::safe_mod_filename(filename){return Err(format!("Invalid modpack file: {}",item.path));}
        if !paths.insert(filename.to_ascii_lowercase()){return Err("Duplicate mod filename".into());}
        let sha512=item.hashes.get("sha512").ok_or("Modpack entry has no SHA-512")?;
        if sha512.len()!=128||!sha512.chars().all(|c|c.is_ascii_hexdigit()) {return Err("Invalid SHA-512 in modpack".into());}
        // Each required file must be sourced from an authenticated Modrinth CDN endpoint.
        let url=item.downloads.into_iter().find(|u|url::Url::parse(u).ok().is_some_and(|parsed|
            parsed.scheme()=="https"&&parsed.host_str()==Some("cdn.modrinth.com")&&parsed.port().is_none()));
        let url=url.ok_or_else(||format!("No approved source for {}",filename))?;
        downloads.push(Download{name:filename.to_string(),url,sha512:sha512.to_owned()});
    }
    // A caller cannot opt into paths that were not declared optional by this archive.
    if selected_optional.len()>optional_files.len() ||
       selected_optional.iter().any(|f|!optional_files.contains(f)) ||
       selected_optional.iter().collect::<HashSet<_>>().len()!=selected_optional.len() {
        return Err("Optional file selection is invalid or changed".into());
    }
    let preview=PackPreview{
        name:pack.name,version_id:pack.version_id,server_id:server.id.clone(),
        fingerprint:sha256_archive(path)?,files:downloads.iter().map(|d|d.name.clone()).collect(),
        config_files:overrides.iter().map(|o|o.dest.clone()).collect(),skipped,optional_files,conflicts:Vec::new(),
    };
    if downloads.is_empty()&&overrides.is_empty()&&preview.optional_files.is_empty(){return Err("No applicable server files in this modpack".into());}
    Ok((preview,downloads,overrides))
}
fn safe_dest(server_root:&Path,relative:&str)->Result<PathBuf,String>{
    if !safe_path(relative){return Err("Unsafe destination path".into());}
    let mut path=server_root.to_path_buf();
    for part in relative.split('/'){
        path.push(part);
        if path.is_symlink(){return Err("Destination contains a symbolic link".into());}
    }
    Ok(path)
}
fn extract_config(path:&Path,staging:&Path,overrides:&[Override])->Result<(),String>{
    let mut zip=ZipArchive::new(fs::File::open(path).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    for (i,entry) in overrides.iter().enumerate(){
        let mut input=zip.by_name(&entry.archive_entry).map_err(|e|e.to_string())?;
        if input.size()>1_000_000{return Err("Config file too large".into());}
        let mut output=fs::File::create(staging.join(format!("config-{i}.part"))).map_err(|e|e.to_string())?;
        let copied=std::io::copy(&mut input,&mut output).map_err(|e|e.to_string())?;
        if copied>1_000_000{return Err("Config file exceeds size limit".into());}
        output.flush().map_err(|e|e.to_string())?;
    }
    Ok(())
}
fn enrich_preview(preview:&mut PackPreview,server:&crate::model::Server)->Result<(),String>{
    let root=Path::new(&server.folder);
    if root.is_symlink()||!root.is_dir(){return Err("Server folder is missing or a symbolic link".into());}
    for dest in preview.files.iter().map(|f|format!("mods/{f}"))
        .chain(preview.config_files.iter().cloned()){
        if safe_dest(root,&dest)?.exists(){preview.conflicts.push(dest);}
    }
    Ok(())
}
fn send_progress(app:&AppHandle,id:&str,step:&str,received:u64,total:Option<u64>,msg:&str){
    let _=app.emit("mobs:installation",TaskProgress{id:id.into(),step:step.into(),received,total,message:msg.into()});
}
#[tauri::command]
pub fn inspect_modpack(state:State<'_,AppState>,server_id:String,archive_path:String)->Result<PackPreview,String>{
    let server=mods::managed_server(&state,&server_id)?;
    let (mut preview,_,_)=plan_pack(Path::new(&archive_path),&server,&[])?;
    enrich_preview(&mut preview,&server)?;
    Ok(preview)
}

#[tauri::command]
pub async fn inspect_remote_modpack(app:AppHandle,state:State<'_,AppState>,server_id:String,version_id:String)->Result<PackPreview,String>{
    let _guard=state.backup_lock.lock().await;
    mods::stopped(&state,&server_id)?;
    let server=mods::managed_server(&state,&server_id)?;
    let path=modpack_online::verified_cached_pack(&app,&state,&server,&version_id).await?;
    let (mut preview,_,_)=plan_pack(&path,&server,&[])?;
    enrich_preview(&mut preview,&server)?;
    Ok(preview)
}

/// Shared, review-gated and rollback-safe commit for local and online packs.
async fn install_plan(app:&AppHandle,state:&AppState,server_id:String,archive:&Path,
    confirmed_fingerprint:String,selected_optional:Vec<String>)->Result<usize,String>{
    let task=format!("modpack-install-{}",Uuid::new_v4());
    send_progress(app,&task,"metadata",0,None,"Checking reviewed modpack and target server");
    let result:Result<usize,String>=async{
        mods::stopped(state,&server_id)?;
        let server=mods::managed_server(state,&server_id)?;
        let root=Path::new(&server.folder);
        if root.is_symlink()||!root.is_dir(){return Err("Server folder is missing or a symbolic link".into());}
        let (plan,downloads,overrides)=plan_pack(archive,&server,&selected_optional)?;
        if plan.fingerprint!=confirmed_fingerprint||plan.server_id!=server_id {return Err("The modpack changed after review".into());}
        if downloads.is_empty()&&overrides.is_empty(){return Err("No files selected for import".into());}
        let mut destinations=Vec::new();
        for item in &downloads{destinations.push(format!("mods/{}",item.name));}
        for o in &overrides{destinations.push(o.dest.clone());}
        for dest in &destinations{
            let path=safe_dest(root,dest)?;
            if path.exists(){return Err(format!("Existing file will not be overwritten: {dest}"));}
        }
        let staging=root.join(format!(".mobs-pack-{}",Uuid::new_v4()));
        fs::create_dir(&staging).map_err(|e|e.to_string())?;
        let result:Result<usize,String>=async{
            let total=downloads.len()+overrides.len();
            for (i,item) in downloads.iter().enumerate(){
                send_progress(app,&task,"pack-files",i as u64,Some(total as u64),&format!("Downloading mod {} ({}/{})",item.name,i+1,downloads.len()));
                mods::verified_download(&item.url,&staging.join(format!("mod-{i}.part")),&item.sha512).await?;
                send_progress(app,&task,"pack-files",(i+1) as u64,Some(total as u64),&format!("Verified {}",item.name));
            }
            // Re-read the source before applying any configuration to detect a changed archive.
            if sha256_archive(archive)?!=plan.fingerprint{return Err("Modpack file changed during download; review again".into());}
            extract_config(archive,&staging,&overrides)?;
            send_progress(app,&task,"install",total as u64,Some(total as u64),"Applying verified modpack files");
            // Hold the lock during the synchronous commit so Start cannot race with file updates.
            let mut processes=state.processes.lock().map_err(|_|"Process lock failed".to_string())?;
            if let Some(child)=processes.get_mut(&server_id){
                if child.try_wait().map_err(|e|e.to_string())?.is_none(){return Err("Stop server before modpack commit".into());}
            }
            // Recheck every destination immediately before applying the batch.
            for dest in &destinations{if safe_dest(root,dest)?.exists(){return Err(format!("File appeared during import: {dest}"));}}
            let mut added=Vec::new();
            for (i,dest) in destinations.iter().enumerate(){
                let target=safe_dest(root,dest)?;
                let result=(||->Result<(),String>{
                    if let Some(parent)=target.parent(){fs::create_dir_all(parent).map_err(|e|e.to_string())?;}
                    let src=if i<downloads.len(){staging.join(format!("mod-{i}.part"))}
                        else {staging.join(format!("config-{}.part",i-downloads.len()))};
                    fs::hard_link(src,&target).map_err(|e|e.to_string())
                })();
                if let Err(e)=result{
                    for p in &added{let _=fs::remove_file(p);}
                    return Err(format!("Import failed; newly installed files rolled back: {e}"));
                }
                added.push(target);
            }
            Ok(added.len())
        }.await;
        let _=fs::remove_dir_all(staging);
        result
    }.await;
    match &result{
        Ok(count)=>send_progress(app,&task,"complete",*count as u64,Some(*count as u64),"Modpack files installed"),
        Err(e)=>send_progress(app,&task,"error",0,None,&format!("Modpack import failed: {e}")),
    }
    result
}
#[tauri::command]
pub async fn import_modpack(app:AppHandle,state:State<'_,AppState>,server_id:String,archive_path:String,
    confirmed_fingerprint:String,selected_optional:Vec<String>)->Result<usize,String>{
    let _file_guard=state.backup_lock.lock().await;
    install_plan(&app,&state,server_id,Path::new(&archive_path),confirmed_fingerprint,selected_optional).await
}
#[tauri::command]
pub async fn import_remote_modpack(app:AppHandle,state:State<'_,AppState>,server_id:String,version_id:String,
    confirmed_fingerprint:String,selected_optional:Vec<String>)->Result<usize,String>{
    let _file_guard=state.backup_lock.lock().await;
    let archive=modpack_online::reviewed_cache(&state,&version_id,&confirmed_fingerprint)?;
    install_plan(&app,&state,server_id,&archive,confirmed_fingerprint,selected_optional).await
}
#[cfg(test)] mod tests{
 use super::*;
 #[test] fn reject_zip_slip(){for p in ["../mods/x.jar","mods/../x.jar","C:/mods/x.jar","mods\\x.jar","/mods/x.jar"]{assert!(!safe_path(p));}}
 #[test] fn allow_only_configuration_overrides(){assert!(config_target("overrides/config/a.toml").is_some());assert!(config_target("server-overrides/defaultconfigs/a.json").is_some());assert!(config_target("overrides/eula.txt").is_none());assert!(config_target("overrides/config/script.sh").is_none());}
}
