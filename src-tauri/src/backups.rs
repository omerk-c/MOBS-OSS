//! Server backups and optional exports to user-selected desktop sync folders.
//! MOBS does not authenticate with Drive/Dropbox or claim remote upload completion.
//! Backups are created only for stopped servers, avoiding inconsistent world snapshots.
use crate::lifecycle::Session;
use crate::{model::Server, storage, AppState};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs::{self, File}, io::{Read, Write}, path::{Component, Path, PathBuf}, thread, time::{Duration, SystemTime, UNIX_EPOCH}};
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupRecord {
    pub id:String, pub server_id:String, pub server_name:String,
    pub created_at:i64, pub archive_path:String,
    pub size_bytes:u64, pub file_count:u64, pub sha256:String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupPolicy {pub server_id:String,pub interval_minutes:u32,pub keep_last:u32,pub backup_on_stop:bool}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct BackupStatus {
    pub server_id:String,pub last_attempt_at:Option<i64>,pub last_success_at:Option<i64>,
    pub last_result:String,pub last_trigger:String,pub last_error:Option<String>,pub next_due_at:Option<i64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirrorPolicy {
    pub server_id:String, pub folder:String, pub auto_export:bool,
    pub last_export_path:Option<String>, pub last_error:Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalBackupPreview {
    pub file_path:String, pub server_name:String, pub game_version:String,
    pub loader:String, pub file_count:u64, pub sha256:String,
}
#[derive(Debug,Serialize,Deserialize)]
struct BackupManifest {format:u32,server:Server}
fn unix_time()->i64{SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64}
fn blocked_running(state:&AppState,id:&str,owner:Option<Session>)->Result<(),String>{
    let entries=state.processes.lock().map_err(|_|"Process lock busy".to_string())?;
    match entries.get(id) {
        None if owner.is_none()=>Ok(()),
        Some(entry) if entry.allows_backup(owner)=>Ok(()),
        _=>Err("Stop the server before backing up or restoring its files".into()),
    }
}
fn safe_files(root:&Path)->Result<Vec<(PathBuf,String,u64)>,String>{
    let mut result=Vec::new();let mut todo=vec![root.to_path_buf()];let mut total=0u64;
    while let Some(dir)=todo.pop(){
        for entry in fs::read_dir(&dir).map_err(|e|e.to_string())? {
            let entry=entry.map_err(|e|e.to_string())?;
            // Same-filesystem trash is recovery-only data, not an active world.
            // Keep backup semantics identical to the central (out-of-root) trash.
            if dir.as_path() == root && entry.file_name().as_os_str() == std::ffi::OsStr::new(".mobs-trash") { continue; }
            let ty=entry.file_type().map_err(|e|e.to_string())?;
            // Never traverse or copy symlinks/junctions/special files into an archive.
            if ty.is_symlink(){return Err(format!("Backup refused: symbolic link detected at {}",entry.path().display()));}
            if ty.is_dir(){todo.push(entry.path());}
            else if ty.is_file(){
                let rel=entry.path().strip_prefix(root).map_err(|e|e.to_string())?.to_path_buf();
                if !rel.components().all(|c|matches!(c,Component::Normal(_))){return Err("Unsafe backup path".into());}
                let name=rel.components().map(|c|c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
                if name==".mobs-backup-manifest.json" {return Err("Reserved backup manifest name exists in server files".into());}
                let size=entry.metadata().map_err(|e|e.to_string())?.len();
                total=total.checked_add(size).ok_or("Backup size overflow")?;
                if total>100_000_000_000u64 || result.len()>=500_000 {return Err("Backup exceeds the safety limits (100 GB / 500,000 files)".into());}
                result.push((entry.path(),name,size));
            }else{return Err("Special filesystem nodes cannot be backed up".into());}
        }
    }
    result.sort_by(|a,b|a.1.cmp(&b.1));
    Ok(result)
}
fn sha256_file(path:&Path)->Result<String,String>{
    let mut file=File::open(path).map_err(|e|e.to_string())?;
    let mut digest=Sha256::new();let mut buf=[0u8;64*1024];
    loop{let n=file.read(&mut buf).map_err(|e|e.to_string())?;if n==0{break;}digest.update(&buf[..n]);}
    Ok(format!("{:x}",digest.finalize()))
}
fn write_archive(root:&Path,output:&Path,server:&Server)->Result<u64,String>{
    let files=safe_files(root)?;
    let file=File::create_new(output).map_err(|e|e.to_string())?;
    let mut writer=ZipWriter::new(file);
    let options=SimpleFileOptions::default().compression_method(CompressionMethod::Deflated)
        .unix_permissions(0o644).large_file(true);
    writer.start_file(".mobs-backup-manifest.json",options).map_err(|e|e.to_string())?;
    let manifest=serde_json::to_vec(&BackupManifest{format:1,server:server.clone()}).map_err(|e|e.to_string())?;
    writer.write_all(&manifest).map_err(|e|e.to_string())?;
    for (source,name,_) in &files {
        writer.start_file(name.as_str(),options).map_err(|e|e.to_string())?;
        let mut input=File::open(source).map_err(|e|e.to_string())?;
        std::io::copy(&mut input,&mut writer).map_err(|e|e.to_string())?;
    }
    writer.finish().map_err(|e|e.to_string())?.sync_all().map_err(|e|e.to_string())?;
    Ok(files.len() as u64)
}
fn owned_backup_path(state:&AppState,record:&BackupRecord)->Result<PathBuf,String>{
    // Never delete or extract arbitrary paths taken from SQLite if storage is tampered with.
    let expected=state.data_dir.join("backups").join(&record.server_id).join(format!("{}.zip",record.id));
    if Uuid::parse_str(&record.id).map(|u|u.to_string()).ok().as_deref()!=Some(record.id.as_str()) ||
       Uuid::parse_str(&record.server_id).map(|u|u.to_string()).ok().as_deref()!=Some(record.server_id.as_str()) {
        return Err("Invalid backup identifier".into());
    }
    // Windows may register a canonical (verbatim) path while state.data_dir
    // is a non-verbatim path. Compare resolved files without trusting an
    // unrelated path stored in SQLite.
    if record.archive_path!=expected.to_string_lossy().as_ref(){
        let registered=fs::canonicalize(&record.archive_path)
            .map_err(|_|"Backup path does not match its registered location".to_string())?;
        let actual=fs::canonicalize(&expected)
            .map_err(|_|"Backup path does not match its registered location".to_string())?;
        if registered!=actual {return Err("Backup path does not match its registered location".into());}
    }
    let storage_root=state.data_dir.join("backups");
    let expected_root=fs::canonicalize(&storage_root).map_err(|e|e.to_string())?;
    let parent=fs::canonicalize(expected.parent().ok_or("Invalid backup location")?).map_err(|e|e.to_string())?;
    if !parent.starts_with(expected_root){return Err("Backup is outside MOBS storage".into());}
    if expected.is_symlink()||!expected.is_file(){return Err("Backup file is missing or symbolic link".into());}
    Ok(expected)
}
fn backup_impl(state:&AppState,server_id:&str,owner:Option<Session>)->Result<BackupRecord,String>{
    backup_impl_with_identity(state,server_id,owner,|| (Uuid::new_v4().to_string(),unix_time()))
}
fn backup_impl_with_identity(state:&AppState,server_id:&str,owner:Option<Session>,identity:impl FnOnce()->(String,i64))->Result<BackupRecord,String>{
    let _exclusive=state.backup_lock.try_lock().map_err(|_|"Backup lock busy".to_string())?;
    blocked_running(state,server_id,owner)?;
    let (server,policy)={
        let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
        (storage::get(&db,server_id)?,storage::backup_policy(&db,server_id)?)
    };
    let root=Path::new(&server.folder);
    if root.is_symlink() || !root.is_dir(){return Err("Server folder is missing or a symbolic link".into());}
    let canonical=fs::canonicalize(root).map_err(|e|e.to_string())?;
    let backups=state.data_dir.join("backups").join(server_id);
    fs::create_dir_all(&backups).map_err(|e|e.to_string())?;
    let canonical_backups=fs::canonicalize(&backups).map_err(|e|e.to_string())?;
    if canonical_backups.starts_with(&canonical) || canonical.starts_with(&canonical_backups){return Err("Backup storage must be outside the server directory".into());}
    let (id,created_at)=identity();
    let destination=canonical_backups.join(format!("{id}.zip"));
    let temp=canonical_backups.join(format!(".{id}.part"));
    let count=match write_archive(&canonical,&temp,&server){Ok(n)=>n,Err(e)=>{let _=fs::remove_file(&temp);return Err(e)}};
    let hash=match sha256_file(&temp){Ok(h)=>h,Err(e)=>{let _=fs::remove_file(&temp);return Err(e)}};
    if let Err(e)=fs::rename(&temp,&destination){let _=fs::remove_file(&temp);return Err(e.to_string());}
    let size=fs::metadata(&destination).map_err(|e|e.to_string())?.len();
    let record=BackupRecord{id,server_id:server.id.clone(),server_name:server.name.clone(),created_at,
        archive_path:destination.to_string_lossy().to_string(),size_bytes:size,file_count:count,sha256:hash};
    let mirror={
        let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
        if let Err(e)=storage::insert_backup(&db,&record,&server){let _=fs::remove_file(&destination);return Err(e);}
        storage::mirror_policy(&db,server_id)?
    };
    // A mirror error never destroys the successful local backup. Persist the warning.
    if mirror.auto_export {
        let result=copy_registered_backup(state,&record,&mirror.folder);
        let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
        match &result {
            Ok(dest)=>storage::note_mirror_result(&db,server_id,Some(dest),None)?,
            Err(reason)=>storage::note_mirror_result(&db,server_id,None,Some(reason))?,
        }
    }
    // Prune only backups that have been registered and only after the new archive is committed.
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    let retention_error=|error:String|format!("New backup {} was saved, but retention failed: {error}",record.id);
    for previous in storage::old_backups(&db,server_id,policy.keep_last).map_err(&retention_error)? {
        // Defense in depth: even an invalid retention policy must not prune
        // the backup this call is about to return.
        if previous.id==record.id {return Err(retention_error("Refusing to prune the new backup".into()));}
        let path=owned_backup_path(state,&previous).map_err(&retention_error)?;
        storage::delete_backup(&db,&previous,||fs::remove_file(&path).map_err(|e|e.to_string()))
            .map_err(&retention_error)?;
    }
    Ok(record)
}
#[tauri::command]
pub fn create_backup(app:AppHandle,state:State<'_,AppState>,server_id:String)->Result<BackupRecord,String>{
    let result=backup_impl(&state,&server_id,None);
    publish_backup_result(&app,&server_id,"manual",&result);
    result
}
#[tauri::command]
pub fn list_backups(state:State<'_,AppState>)->Result<Vec<BackupRecord>,String>{
    storage::backups(&*state.db.lock().map_err(|_|"Database busy".to_string())?)
}
#[tauri::command]
pub fn set_backup_policy(state:State<'_,AppState>,server_id:String,interval_minutes:u32,keep_last:u32,backup_on_stop:bool)->Result<BackupPolicy,String>{
    if ![0,15,30,60,360,720,1440].contains(&interval_minutes) || !(1..=30).contains(&keep_last){return Err("Invalid backup schedule or retention count".into());}
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    storage::get(&db,&server_id)?;
    let policy=BackupPolicy{server_id,interval_minutes,keep_last,backup_on_stop};
    storage::set_backup_policy(&db,&policy)?;
    Ok(policy)
}
#[tauri::command]
pub fn get_backup_policy(state:State<'_,AppState>,server_id:String)->Result<BackupPolicy,String>{
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    storage::get(&db,&server_id)?;
    storage::backup_policy(&db,&server_id)
}
#[tauri::command]
pub fn get_backup_status(state:State<'_,AppState>,server_id:String)->Result<BackupStatus,String>{
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    storage::get(&db,&server_id)?;
    storage::backup_status(&db,&server_id)
}
#[tauri::command]
pub fn delete_backup(state:State<'_,AppState>,backup_id:String)->Result<(),String>{
    let _guard=state.backup_lock.try_lock().map_err(|_|"File operations busy".to_string())?;
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    let (record,_)=storage::backup_record(&db,&backup_id)?;
    let path=owned_backup_path(&state,&record)?;
    storage::delete_backup(&db,&record,||fs::remove_file(&path).map_err(|e|e.to_string()))
}
fn safe_zip_name(name:&Path)->bool{
    !name.as_os_str().is_empty() && !name.is_absolute() && name.components().all(|c|matches!(c,Component::Normal(_)))
}
fn extract_restore(zip_path:&Path,stage:&Path,expected:&Server)->Result<(),String>{
    let mut zip=ZipArchive::new(File::open(zip_path).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    if zip.len()>500_002 {return Err("Too many files in the backup".into());}
    let mut bytes=0u64;
    let mut seen=std::collections::HashSet::new();
    let mut manifest_ok=false;
    for i in 0..zip.len(){
        let mut entry=zip.by_index(i).map_err(|e|e.to_string())?;
        let name=entry.enclosed_name().ok_or("Unsafe path inside backup")?.to_path_buf();
        if !safe_zip_name(&name){return Err("Unsafe backup entry".into());}
        if !seen.insert(name.clone()){return Err("Duplicate filename inside backup".into());}
        if entry.unix_mode().is_some_and(|mode|mode & 0o170000==0o120000){return Err("Backup contains a symbolic link".into());}
        if name==Path::new(".mobs-backup-manifest.json"){
            if entry.size()>32_768{return Err("Backup manifest is too large".into());}
            let mut data=Vec::new();entry.read_to_end(&mut data).map_err(|e|e.to_string())?;
            let manifest:BackupManifest=serde_json::from_slice(&data).map_err(|e|e.to_string())?;
            if manifest.format!=1 || manifest.server.id!=expected.id || manifest.server.folder!=expected.folder {
                return Err("Backup manifest does not match the registered source".into());
            }
            manifest_ok=true;
            continue;
        }
        bytes=bytes.checked_add(entry.size()).ok_or("Backup size overflow")?;
        if bytes>100_000_000_000{return Err("Restored data exceeds 100 GB safety cap".into());}
        let output=stage.join(&name);
        if entry.is_dir(){fs::create_dir_all(&output).map_err(|e|e.to_string())?;continue;}
        if let Some(parent)=output.parent(){fs::create_dir_all(parent).map_err(|e|e.to_string())?;}
        let mut file=File::create_new(&output).map_err(|e|e.to_string())?;
        std::io::copy(&mut entry,&mut file).map_err(|e|e.to_string())?;
    }
    if !manifest_ok{return Err("Backup manifest is missing".into());}
    Ok(())
}
#[tauri::command]
pub fn restore_backup(state:State<'_,AppState>,backup_id:String)->Result<Server,String>{
    let _exclusive=state.backup_lock.try_lock().map_err(|_|"Backup lock busy".to_string())?;
    let (record,original)={let db=state.db.lock().map_err(|_|"Database busy".to_string())?;storage::backup_record(&db,&backup_id)?};
    if record.server_id!=original.id {return Err("Backup metadata does not match its source".into());}
    blocked_running(&state,&record.server_id,None)?;
    let file=owned_backup_path(&state,&record)?;
    if sha256_file(&file)?!=record.sha256{return Err("Backup failed SHA-256 verification".into());}
    let original_path=Path::new(&original.folder);
    let parent=original_path.parent().ok_or("Invalid original server location")?;
    // Parent must already exist; never invent or overwrite an old user directory.
    let canonical_parent=fs::canonicalize(parent).map_err(|e|format!("Restore parent is missing: {e}"))?;
    let basename=original_path.file_name().and_then(|x|x.to_str()).unwrap_or("server");
    let basename:String=basename.chars().map(|c|if c.is_ascii_alphanumeric()||c=='-'||c=='_' {c}else{'-'}).take(45).collect();
    let token=Uuid::new_v4().to_string();
    let final_dir=canonical_parent.join(format!("{basename}-restored-{}",&token[..8]));
    let stage=canonical_parent.join(format!(".{basename}.mobs-restoring-{token}"));
    if final_dir.exists() || final_dir.symlink_metadata().is_ok(){return Err("Restore destination already exists".into());}
    fs::create_dir(&stage).map_err(|e|e.to_string())?;
    if let Err(e)=extract_restore(&file,&stage,&original){let _=fs::remove_dir_all(&stage);return Err(e);}
    if let Err(e)=fs::rename(&stage,&final_dir){let _=fs::remove_dir_all(&stage);return Err(e.to_string());}
    let new_server=Server{id:Uuid::new_v4().to_string(),name:format!("{} (restored)",original.name),
        folder:final_dir.to_string_lossy().to_string(),..original};
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    if let Err(e)=storage::insert_restored(&db,&new_server){
        // Preserve recovered data rather than deleting it when database insertion fails.
        return Err(format!("Files restored to {} but registering the server failed: {e}",final_dir.display()));
    }
    Ok(new_server)
}

fn publish_backup_result(app:&AppHandle,server_id:&str,trigger:&str,result:&Result<BackupRecord,String>){
    let state=app.state::<AppState>();
    let (outcome,error)=match result {
        Ok(_)=>("success",None),
        Err(msg) if msg.contains("Stop the server before backing up")=>("skipped_running",Some(msg.as_str())),
        Err(msg) if msg=="Backup lock busy"=>("skipped_busy",Some(msg.as_str())),
        Err(msg)=>("error",Some(msg.as_str())),
    };
    let status={
        let db=match state.db.lock(){Ok(db)=>db,Err(_)=>return};
        if storage::note_backup_run(&db,server_id,unix_time(),outcome,trigger,error).is_err(){return;}
        storage::backup_status(&db,server_id).ok()
    };
    if let Some(status)=status {let _=app.emit("mobs:backup-status",status);}
    if let Ok(record)=result {let _=app.emit("mobs:backup-created",record.clone());}
}
fn run_automatic_backup(app:&AppHandle,server_id:&str,trigger:&str,owner:Option<Session>)->Result<(),String>{
    let state=app.state::<AppState>();
    // A policy may be disabled while a worker is waiting for the backup lock.
    let enabled={
        let db=state.db.lock().map_err(|_|"Database busy")?;
        let policy=storage::backup_policy(&db,server_id)?;
        storage::get(&db,server_id)?;
        if trigger=="stop" {policy.backup_on_stop} else {policy.interval_minutes>0}
    };
    if !enabled {return Ok(());}
    // A clean shutdown must not be lost just because another managed server is
    // being archived. Wait up to 60 seconds for the global file-operation lock.
    let mut wait_seconds=0u32;
    let result=loop {
        let attempt=backup_impl(&state,server_id,owner);
        if trigger=="stop" && matches!(&attempt,Err(message) if message=="Backup lock busy") && wait_seconds<60 {
            wait_seconds+=1;
            thread::sleep(Duration::from_secs(1));
            continue;
        }
        break attempt;
    };
    publish_backup_result(app,server_id,trigger,&result);
    result.map(|_|())
}
/// Called only for a managed server that has exited after MOBS successfully sent `stop`.
pub(crate) fn on_clean_server_stop(app:&AppHandle,server_id:&str,session:Session)->Result<(),String>{
    // Already on the exit worker. Keep the entry until this attempt returns.
    run_automatic_backup(app,server_id,"stop",Some(session))
}
pub fn start_scheduler(app:AppHandle){
    thread::spawn(move||loop {
        thread::sleep(Duration::from_secs(60));
        let state=app.state::<AppState>();
        let due={
            match state.db.lock(){Ok(db)=>storage::due_backups(&db,unix_time()).unwrap_or_default(),Err(_)=>Vec::new()}
        };
        for server_id in due {let _=run_automatic_backup(&app,&server_id,"interval",None);}
    });
}

// A Drive/Dropbox folder is still a LOCAL folder. The provider's desktop client
// is responsible for actual upload; no OAuth tokens are stored or guessed.
fn validated_mirror_folder(state:&AppState,server_id:&str,folder:&str)->Result<PathBuf,String>{
    if folder.trim().is_empty() || folder.len()>4096 {return Err("Choose an existing sync directory".into());}
    let requested=Path::new(folder);
    if requested.is_symlink() || !requested.is_dir(){return Err("Sync destination must be an existing real directory".into());}
    let dest=fs::canonicalize(requested).map_err(|e|e.to_string())?;
    if dest.parent().is_none() || dirs::home_dir().and_then(|h|fs::canonicalize(h).ok()).as_deref()==Some(dest.as_path()) {
        return Err("Choose a dedicated backup subfolder, not the home or filesystem root".into());
    }
    if let Ok(data)=fs::canonicalize(&state.data_dir){
        if dest.starts_with(&data) || data.starts_with(&dest){return Err("Sync folder must be separate from MOBS application data".into());}
    }
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    storage::get(&db,server_id)?;
    for server in storage::all(&db)? {
        if let Ok(srv)=fs::canonicalize(&server.folder){
            if dest.starts_with(&srv) || srv.starts_with(&dest){return Err("Sync folder cannot overlap a managed server".into());}
        }
    }
    Ok(dest)
}
fn copy_registered_backup(state:&AppState,record:&BackupRecord,folder:&str)->Result<String,String>{
    let destdir=validated_mirror_folder(state,&record.server_id,folder)?;
    let source=owned_backup_path(state,record)?;
    if sha256_file(&source)?!=record.sha256{return Err("Local backup SHA-256 does not match its record".into());}
    let output=destdir.join(format!("mobs-{}-{}.zip",record.server_id,record.id));
    if output.symlink_metadata().is_ok(){
        if output.is_symlink() || !output.is_file(){return Err("Backup export target is not a regular file".into());}
        if sha256_file(&output)?==record.sha256 {return Ok(output.to_string_lossy().to_string());}
        return Err("Different data already exists under the same backup filename".into());
    }
    let temp=destdir.join(format!(".mobs-export-{}.part",Uuid::new_v4()));
    let copied=(||->Result<(),String>{
        let mut src=File::open(&source).map_err(|e|e.to_string())?;
        let mut dst=File::create_new(&temp).map_err(|e|e.to_string())?;
        let bytes=std::io::copy(&mut src,&mut dst).map_err(|e|e.to_string())?;
        if bytes!=record.size_bytes {return Err("Source changed during export".into());}
        dst.flush().map_err(|e|e.to_string())?;
        dst.sync_all().map_err(|e|e.to_string())?;
        if sha256_file(&temp)?!=record.sha256{return Err("Export SHA-256 verification failed".into());}
        // Both paths are in the destination directory. A hard link is atomic
        // and refuses to replace an existing file (unlike Unix rename).
        fs::hard_link(&temp,&output).map_err(|e|format!("Cannot publish export without overwriting an existing file: {e}"))?;
        Ok(())
    })();
    let _=fs::remove_file(&temp);
    copied?;
    Ok(output.to_string_lossy().to_string())
}
#[tauri::command]
pub fn get_mirror_policy(state:State<'_,AppState>,server_id:String)->Result<MirrorPolicy,String>{
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    storage::get(&db,&server_id)?;
    storage::mirror_policy(&db,&server_id)
}
#[tauri::command]
pub fn set_mirror_policy(state:State<'_,AppState>,server_id:String,folder:String,auto_export:bool)->Result<MirrorPolicy,String>{
    let _exclusive=state.backup_lock.try_lock().map_err(|_|"Backup lock busy".to_string())?;
    let valid=if folder.trim().is_empty() && !auto_export {String::new()}
        else {validated_mirror_folder(&state,&server_id,&folder)?.to_string_lossy().to_string()};
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    storage::get(&db,&server_id)?;
    let new=MirrorPolicy{server_id,folder:valid,auto_export,last_export_path:None,last_error:None};
    storage::save_mirror_policy(&db,&new)?;
    Ok(new)
}
#[tauri::command]
pub fn export_backup(state:State<'_,AppState>,backup_id:String)->Result<String,String>{
    let _exclusive=state.backup_lock.try_lock().map_err(|_|"Backup lock busy".to_string())?;
    let (record,policy)={
        let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
        let (record,_)=storage::backup_record(&db,&backup_id)?;
        (record.clone(),storage::mirror_policy(&db,&record.server_id)?)
    };
    let result=copy_registered_backup(&state,&record,&policy.folder);
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    match &result {
        Ok(dest)=>storage::note_mirror_result(&db,&record.server_id,Some(dest),None)?,
        Err(e)=>storage::note_mirror_result(&db,&record.server_id,None,Some(e))?,
    }
    result
}
fn validated_external_zip(path:&str)->Result<PathBuf,String>{
    let source=Path::new(path);
    if source.is_symlink() || !source.is_file(){return Err("Choose an existing non-symlink ZIP file".into());}
    if source.extension().and_then(|x|x.to_str()).map(|x|!x.eq_ignore_ascii_case("zip")).unwrap_or(true){
        return Err("Only .zip backups are supported".into());
    }
    if fs::metadata(source).map_err(|e|e.to_string())?.len()>100_000_000_000u64 {
        return Err("ZIP exceeds 100 GB limit".into());
    }
    fs::canonicalize(source).map_err(|e|e.to_string())
}
fn inspect_external(path:&Path)->Result<(ExternalBackupPreview,Server),String>{
    let mut zip=ZipArchive::new(File::open(path).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    if zip.len()>500_002 {return Err("ZIP has too many entries".into());}
    let mut seen=HashSet::new();
    let mut sum=0u64;
    let mut source:Option<Server>=None;
    let mut files=0u64;
    for i in 0..zip.len(){
        let mut entry=zip.by_index(i).map_err(|e|e.to_string())?;
        let name=entry.enclosed_name().ok_or("Unsafe ZIP path")?.to_path_buf();
        if !safe_zip_name(&name) || !seen.insert(name.clone()){return Err("Invalid or repeated ZIP entry".into());}
        if entry.unix_mode().is_some_and(|mode|mode & 0o170000==0o120000){return Err("ZIP contains a symbolic link".into());}
        if name==Path::new(".mobs-backup-manifest.json") {
            if entry.size()>32_768{return Err("Backup manifest exceeds 32 KB".into());}
            let mut bytes=Vec::new();entry.read_to_end(&mut bytes).map_err(|e|e.to_string())?;
            let manifest:BackupManifest=serde_json::from_slice(&bytes).map_err(|e|e.to_string())?;
            if manifest.format!=1 {return Err("Unsupported backup format".into());}
            let mut s=manifest.server;
            // A ZIP digest binds the preview to the bytes, not to a trusted executable.
            s.java_path.clear();
            if s.name.len()>64 || s.name.trim().len()<2 || s.id.len()>100 ||
                !["jar","args"].contains(&s.launch_kind.as_str()) ||
                !safe_zip_name(Path::new(&s.launch_target)) ||
                !["fabric","forge","neoforge","quilt","vanilla","paper","spigot","purpur","velocity"].contains(&s.loader.as_str()) || !(512..=65536).contains(&s.memory_mb) {
                return Err("Backup contains invalid server metadata".into());
            }
            source=Some(s);
        } else {
            sum=sum.checked_add(entry.size()).ok_or("ZIP size overflow")?;
            if sum>100_000_000_000 {return Err("Uncompressed ZIP exceeds 100 GB".into());}
            if !entry.is_dir(){files+=1;}
        }
    }
    let s=source.ok_or("Not a MOBS backup (manifest missing)")?;
    let hash=sha256_file(path)?;
    let preview=ExternalBackupPreview{file_path:path.to_string_lossy().to_string(),server_name:s.name.clone(),
        game_version:s.game_version.clone(),loader:s.loader.clone(),file_count:files,sha256:hash};
    Ok((preview,s))
}
#[tauri::command]
pub fn inspect_external_backup(file_path:String)->Result<ExternalBackupPreview,String>{
    let file=validated_external_zip(&file_path)?;
    Ok(inspect_external(&file)?.0)
}
#[tauri::command]
pub fn restore_external_backup(state:State<'_,AppState>,file_path:String,expected_sha256:String,confirm_name:String)->Result<Server,String>{
    restore_external_impl(&state,file_path,expected_sha256,confirm_name)
}

fn restore_external_impl(state:&AppState,file_path:String,expected_sha256:String,confirm_name:String)->Result<Server,String>{
    let _exclusive=state.backup_lock.try_lock().map_err(|_|"Backup lock busy".to_string())?;
    let file=validated_external_zip(&file_path)?;
    let (preview,original)=inspect_external(&file)?;
    if preview.sha256!=expected_sha256 || preview.server_name!=confirm_name {
        return Err("Backup changed after preview or server name confirmation differs".into());
    }
    let settings=storage::read_settings(&state.data_dir)?;
    // Resolve before creating or extracting any user-supplied files.
    let java_path=crate::java::restore_preference(&settings.java_path);
    let chosen=Path::new(&settings.server_directory);
    if chosen.is_symlink(){return Err("Default server directory must not be a symbolic link".into());}
    fs::create_dir_all(chosen).map_err(|e|e.to_string())?;
    let parent=fs::canonicalize(chosen).map_err(|e|e.to_string())?;
    if parent.parent().is_none(){return Err("Cannot restore directly under filesystem root".into());}
    let basename:String=original.name.chars()
        .map(|ch|if ch.is_ascii_alphanumeric()||ch=='-'||ch=='_' {ch}else{'-'})
        .take(40).collect();
    let base=if basename.trim_matches('-').is_empty(){"server"}else{basename.as_str()};
    let token=Uuid::new_v4().to_string();
    let final_dir=parent.join(format!("{base}-cloud-restored-{}",&token[..8]));
    let stage=parent.join(format!(".{base}.mobs-cloud-restoring-{token}"));
    if final_dir.symlink_metadata().is_ok(){return Err("Restore destination exists".into());}
    fs::create_dir(&stage).map_err(|e|e.to_string())?;
    // extract_restore validates all file paths and checks the embedded source ID.
    if let Err(e)=extract_restore(&file,&stage,&original){let _=fs::remove_dir_all(&stage);return Err(e);}
    // Detect a file changed by a sync client during extraction, before publication.
    if sha256_file(&file)?!=expected_sha256 {
        let _=fs::remove_dir_all(&stage);
        return Err("Backup changed while restoring; no server was created".into());
    }
    if let Err(e)=fs::rename(&stage,&final_dir){let _=fs::remove_dir_all(&stage);return Err(e.to_string());}
    let recovered=Server{id:Uuid::new_v4().to_string(),java_path,name:format!("{} (cloud restored)",original.name),
        folder:final_dir.to_string_lossy().to_string(),..original};
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    if let Err(e)=storage::insert_restored(&db,&recovered){
        return Err(format!("Files restored to {}, but database registration failed: {e}",final_dir.display()));
    }
    Ok(recovered)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unsafe_zip_names(){for s in ["../data","/root","a/../../b",".",""]{assert!(!safe_zip_name(Path::new(s)));}assert!(safe_zip_name(Path::new("world/region/r.0.0.mca")));}
    #[test]
    fn backup_skips_hidden_local_trash_but_keeps_live_files() {
        let root=std::env::temp_dir().join(format!("mobs-backup-trash-{}",Uuid::new_v4()));
        fs::create_dir_all(root.join(".mobs-trash/removed-world")).unwrap();
        fs::create_dir_all(root.join("world")).unwrap();
        fs::write(root.join(".mobs-trash/removed-world/data.bin"),b"removed").unwrap();
        fs::write(root.join("world/live.dat"),b"live").unwrap();
        let files=safe_files(&root).unwrap();
        assert_eq!(files.len(),1);
        assert_eq!(files[0].1,"world/live.dat");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn mirrored_backup_preview_roundtrip(){
        let dir=std::env::temp_dir().join(format!("mobs-mirror-test-{}",Uuid::new_v4()));
        fs::create_dir_all(dir.join("server")).unwrap();
        let srv=Server{id:"source-test".into(),name:"Cloud test".into(),folder:dir.join("server").to_string_lossy().into(),
          game_version:"1.21".into(),loader:"fabric".into(),loader_version:"0.16".into(),java_path:"java".into(),
          memory_mb:2048,launch_kind:"jar".into(),launch_target:"server.jar".into()};
        fs::write(dir.join("server").join("server.jar"),b"demo").unwrap();
        let zip=dir.join("snapshot.zip");
        write_archive(&dir.join("server"),&zip,&srv).unwrap();
        let (info,meta)=inspect_external(&zip).unwrap();
        assert!(meta.java_path.is_empty(), "external manifest must not select Java");
        assert_eq!(info.server_name,"Cloud test");
        assert_eq!(meta.game_version,"1.21");
        assert_eq!(info.file_count,1);
        assert_eq!(info.sha256,sha256_file(&zip).unwrap());
        fs::remove_dir_all(dir).unwrap();
    }
    fn test_state(data_dir:PathBuf,db:rusqlite::Connection)->crate::AppState {
        crate::AppState{data_dir,db:std::sync::Mutex::new(db),
            processes:std::sync::Mutex::new(std::collections::HashMap::new()),
            restarts:crate::restart::RestartBook::default(),
            metrics:std::sync::Mutex::new(crate::metrics::MetricsSampler::new()),
            player_tracking:std::sync::Mutex::new(std::collections::HashMap::new()),
            exit_reports:std::sync::Mutex::new(std::collections::HashMap::new()),
            http:crate::versions::client().unwrap(),
            last_update_check:std::sync::Mutex::new(None),
            update_install_lock:tokio::sync::Mutex::new(()),
            backup_lock:tokio::sync::Mutex::new(()),
            playit_control:tokio::sync::Mutex::new(()),
            playit_auto_owned:std::sync::Mutex::new(false),
            playit_auto_owner_pid:std::sync::Mutex::new(None),
            playit_auto_events:std::sync::Mutex::new(std::collections::HashMap::new()),
            console_history:std::sync::Mutex::new(std::collections::HashMap::new()),
            console_sequence:std::sync::atomic::AtomicU64::new(0)}
    }

    #[test]
    fn late_player_cleanup_does_not_reset_reused_pid() {
        let state=test_state(PathBuf::new(),rusqlite::Connection::open_in_memory().unwrap());
        let old=Session{pid:12,start:1};
        let current=Session{pid:12,start:2};
        crate::players::begin_player_tracking(&state,"a",current);
        crate::players::reset_player_tracking(&state,"a",old);
        assert_eq!(state.player_tracking.lock().unwrap()["a"].session,Some(current));
        crate::players::reset_player_tracking(&state,"a",current);
        assert!(state.player_tracking.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn external_java_is_local_or_pending_and_never_probes_manifest() {
        let base=std::env::temp_dir().join(format!("mobs-java-{}",Uuid::new_v4()));
        let root=base.join("source");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("server.jar"),b"placeholder").unwrap();
        let data=base.join("data");
        let db_path=data.join("mobs.sqlite3");
        let state=test_state(data.clone(),storage::init_db(&db_path).unwrap());
        let zip=base.join("external.zip");
        let source=Server{id:"source".into(),name:"Fixture".into(),folder:root.to_string_lossy().into(),
            loader:"velocity".into(),game_version:"3.4.0".into(),loader_version:"3.4.0".into(),
            java_path:"archive-only-marker".into(),memory_mb:2048,launch_kind:"jar".into(),launch_target:"server.jar".into()};
        write_archive(&root,&zip,&source).unwrap();
        let hash=sha256_file(&zip).unwrap();
        let mut settings=crate::model::Settings{server_directory:base.join("out").to_string_lossy().into(),
            java_path:String::new(),..Default::default()};
        storage::save_settings(&data,&settings).unwrap();
        let restore=|digest:&str| restore_external_impl(&state,zip.to_string_lossy().into_owned(),digest.into(),source.name.clone());
        assert!(restore(&"0".repeat(64)).is_err());
        assert!(!base.join("out").exists());
        assert!(storage::all(&state.db.lock().unwrap()).unwrap().is_empty());
        let pending=restore(&hash).unwrap();
        assert!(pending.java_path.is_empty());
        let report=crate::java::check_server_with_probe(&state.http,&data,&pending,|_|panic!("pending probe")).await;
        assert_eq!(report.status,"missing");
        let chosen=base.join(if cfg!(windows){"java.exe"}else{"java"});
        fs::write(&chosen,b"inert fixture").unwrap();
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&chosen,fs::Permissions::from_mode(0o600)).unwrap();
            assert!(crate::java::restore_preference(chosen.to_str().unwrap()).is_empty());
            fs::set_permissions(&chosen,fs::Permissions::from_mode(0o700)).unwrap();
        }
        settings.java_path=chosen.to_str().unwrap().into();
        storage::save_settings(&data,&settings).unwrap();
        let local=restore(&hash).unwrap();
        assert_ne!(local.id,pending.id);
        assert_eq!(local.java_path,settings.java_path);
        let local_backup=backup_impl(&state,&local.id,None).unwrap();
        drop(state);
        let db=storage::init_db(&db_path).unwrap();
        assert_eq!(storage::backup_record(&db,&local_backup.id).unwrap().1.java_path,settings.java_path);
        assert!(storage::get(&db,&pending.id).unwrap().java_path.is_empty());
        let saved=storage::get(&db,&local.id).unwrap();
        let client=crate::versions::client().unwrap();
        let report=crate::java::check_server_with_probe(&client,&data,&saved,|path|{
            assert_eq!(path,settings.java_path);
            Ok(crate::model::JavaRuntime{path:path.into(),major:21,version:"fake".into()})
        }).await;
        assert_eq!(report.status,"compatible");
        // Explicit local selection is persisted for the previously pending server too.
        storage::set_server_java_path(&db,&pending.id,&settings.java_path).unwrap();
        drop(db);
        let db=storage::init_db(&db_path).unwrap();
        assert_eq!(storage::get(&db,&pending.id).unwrap().java_path,settings.java_path);
        drop(db);
        fs::remove_dir_all(base).unwrap();
    }

    fn retention_state()->(PathBuf,AppState,Server){
        let base=std::env::temp_dir().join(format!("mobs-retention-{}",Uuid::new_v4()));
        let root=base.join("server");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("server.jar"),b"fixture").unwrap();
        let data=base.join("data");
        let db=storage::init_db(&data.join("mobs.sqlite3")).unwrap();
        let server=Server{id:Uuid::new_v4().to_string(),name:"Retention test".into(),folder:root.to_string_lossy().into(),
            game_version:"1.21".into(),loader:"fabric".into(),loader_version:"1".into(),
            java_path:"java".into(),memory_mb:2048,launch_kind:"jar".into(),launch_target:"server.jar".into()};
        storage::insert(&db,&server).unwrap();
        storage::set_backup_policy(&db,&BackupPolicy{server_id:server.id.clone(),interval_minutes:0,keep_last:1,backup_on_stop:true}).unwrap();
        (base,test_state(data,db),server)
    }
    #[test]
    fn st02_04_completed_archive_is_never_pruned_in_either_uuid_order(){
        let low="00000000-0000-4000-8000-000000000001";
        let mid="88888888-8888-4888-8888-888888888888";
        let high="ffffffff-ffff-4fff-bfff-ffffffffffff";
        for ids in [[high,mid,low],[low,mid,high]]{
            for keep in [1,2]{
                let (base,state,server)=retention_state();
                storage::set_backup_policy(&state.db.lock().unwrap(),&BackupPolicy{
                    server_id:server.id.clone(),interval_minutes:0,keep_last:keep,backup_on_stop:true}).unwrap();
                let mut created=Vec::new();
                for (i,id) in ids.iter().enumerate(){
                    let payload=format!("world revision {i}");
                    fs::write(Path::new(&server.folder).join("server.jar"),payload.as_bytes()).unwrap();
                    let record=backup_impl_with_identity(&state,&server.id,None,|| (id.to_string(),123456)).unwrap();
                    assert_eq!(record.id,*id);
                    let path=Path::new(&record.archive_path);
                    assert_eq!(sha256_file(path).unwrap(),record.sha256);
                    let mut zip=ZipArchive::new(File::open(path).unwrap()).unwrap();
                    let mut contents=String::new();
                    zip.by_name("server.jar").unwrap().read_to_string(&mut contents).unwrap();
                    assert_eq!(contents,payload);
                    drop(zip);
                    let db=state.db.lock().unwrap();
                    assert_eq!(storage::backup_record(&db,&record.id).unwrap().0.sha256,record.sha256);
                    created.push(record);
                    let retained=storage::backups(&db).unwrap();
                    assert_eq!(retained.iter().map(|r|r.id.as_str()).collect::<Vec<_>>(),
                        ids[..=i].iter().rev().take(keep as usize).copied().collect::<Vec<_>>());
                    for (j,r) in created.iter().enumerate(){
                        assert_eq!(Path::new(&r.archive_path).exists(),i-j<keep as usize);
                    }
                }
                let data=state.data_dir.clone();
                drop(state);
                let db=storage::init_db(&data.join("mobs.sqlite3")).unwrap();
                let retained=storage::backups(&db).unwrap();
                assert_eq!(retained.iter().map(|r|r.id.as_str()).collect::<Vec<_>>(),
                    ids.iter().rev().take(keep as usize).copied().collect::<Vec<_>>());
                for r in retained {assert_eq!(sha256_file(Path::new(&r.archive_path)).unwrap(),r.sha256);}
                drop(db);
                fs::remove_dir_all(base).unwrap();
            }
        }
    }
    #[test]
    fn st02_04_failed_unlink_restores_exact_index_row(){
        let (base,state,server)=retention_state();
        let record=backup_impl(&state,&server.id,None).unwrap();
        {
            let db=state.db.lock().unwrap();
            let snapshot=|| db.query_row("SELECT creation_seq,server_json,sha256 FROM backups WHERE id=?1",
                [&record.id],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?))).unwrap();
            let before=snapshot();
            let result=storage::delete_backup(&db,&record,||Err("fixture unlink refused".into()));
            assert!(result.unwrap_err().contains("fixture unlink refused"));
            assert_eq!(snapshot(),before);
            assert_eq!(sha256_file(Path::new(&record.archive_path)).unwrap(),record.sha256);
            storage::delete_backup(&db,&record,||fs::remove_file(&record.archive_path).map_err(|e|e.to_string())).unwrap();
            assert!(storage::backup_record(&db,&record.id).is_err());
            assert!(!Path::new(&record.archive_path).exists());
        }
        drop(state);
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn st02_04_invalid_prune_path_reports_failure_and_keeps_new_backup(){
        let (base,state,server)=retention_state();
        let old=backup_impl(&state,&server.id,None).unwrap();
        let old_path=Path::new(&old.archive_path);
        fs::remove_file(old_path).unwrap();
        fs::create_dir(old_path).unwrap();
        {
            let db=state.db.lock().unwrap();
            db.execute("UPDATE backups SET created_at=0 WHERE id=?1",[&old.id]).unwrap();
        }
        let error=backup_impl(&state,&server.id,None).unwrap_err();
        assert!(error.contains("was saved, but retention failed"));
        {
            let db=state.db.lock().unwrap();
            storage::note_backup_run(&db,&server.id,123456,"error","stop",Some(&error)).unwrap();
            let status=storage::backup_status(&db,&server.id).unwrap();
            assert_eq!(status.last_result,"error");
            assert_eq!(status.last_success_at,None);
            assert_eq!(status.last_error.as_deref(),Some(error.as_str()));
            let rows=storage::backups(&db).unwrap();
            assert_eq!(rows.len(),2);
            assert_ne!(rows[0].id,old.id);
            assert_eq!(sha256_file(Path::new(&rows[0].archive_path)).unwrap(),rows[0].sha256);
            assert!(old_path.is_dir());
        }
        drop(state);
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn st02_04_sqlite_delete_failure_keeps_both_verified_archives(){
        let (base,state,server)=retention_state();
        let old=backup_impl(&state,&server.id,None).unwrap();
        {
            let db=state.db.lock().unwrap();
            db.execute("UPDATE backups SET created_at=0 WHERE id=?1",[&old.id]).unwrap();
            db.execute_batch("CREATE TRIGGER fail_prune BEFORE DELETE ON backups BEGIN SELECT RAISE(ABORT,'fixture delete failure'); END;").unwrap();
        }
        assert!(backup_impl(&state,&server.id,None).is_err());
        {
            let db=state.db.lock().unwrap();
            let rows=storage::backups(&db).unwrap();
            assert_eq!(rows.len(),2);
            for row in rows{assert_eq!(sha256_file(Path::new(&row.archive_path)).unwrap(),row.sha256);}
        }
        drop(state);
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn automatic_mirror_copy_keeps_local_backup_and_rejects_conflicts(){
        let base=std::env::temp_dir().join(format!("mobs-sync-test-{}",Uuid::new_v4()));
        let root=base.join("server");
        let mirrored=base.join("Dropbox").join("MOBS");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&mirrored).unwrap();
        fs::write(root.join("server.jar"),b"dummy jar").unwrap();
        let data_dir=base.join("state");
        let db=storage::init_db(&data_dir.join("mobs.sqlite3")).unwrap();
        let srv=Server{id:Uuid::new_v4().to_string(),name:"Sync test".into(),folder:root.to_string_lossy().into(),
            game_version:"1.21".into(),loader:"fabric".into(),loader_version:"0.16".into(),
            java_path:"java".into(),memory_mb:2048,launch_kind:"jar".into(),launch_target:"server.jar".into()};
        storage::insert(&db,&srv).unwrap();
        let policy=MirrorPolicy{server_id:srv.id.clone(),folder:mirrored.to_string_lossy().into(),
            auto_export:true,last_export_path:None,last_error:None};
        storage::save_mirror_policy(&db,&policy).unwrap();
        let state=test_state(data_dir,db);
        let record=backup_impl(&state,&srv.id,None).unwrap();
        assert!(Path::new(&record.archive_path).exists());
        let copied=mirrored.join(format!("mobs-{}-{}.zip",srv.id,record.id));
        assert_eq!(sha256_file(&copied).unwrap(),record.sha256);
        // On Windows the returned canonical path may use \\?\ or a long filename,
        // while temp_dir() can use an 8.3 path. Compare file identity, not spelling.
        let reported=copy_registered_backup(&state,&record,&policy.folder).unwrap();
        assert_eq!(fs::canonicalize(reported).unwrap(),fs::canonicalize(&copied).unwrap());
        fs::write(&copied,b"different").unwrap();
        assert!(copy_registered_backup(&state,&record,&policy.folder).is_err());
        drop(state); // Close SQLite before removing the fixture on Windows.
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn backup_roundtrip_without_overwrite(){
        let root=std::env::temp_dir().join(format!("mobs-backup-test-{}",Uuid::new_v4()));
        fs::create_dir_all(root.join("world/region")).unwrap();
        fs::write(root.join("world/region/r.0.0.mca"),b"hello world").unwrap();
        let server=Server{id:"id".into(),name:"Test".into(),folder:root.to_string_lossy().into(),game_version:"26.3".into(),loader:"fabric".into(),loader_version:"1".into(),java_path:"java".into(),memory_mb:2048,launch_kind:"jar".into(),launch_target:"fabric-server-launch.jar".into()};
        let zipfile=root.with_extension("zip");let restored=root.with_extension("restored");
        assert_eq!(write_archive(&root,&zipfile,&server).unwrap(),1);
        fs::create_dir(&restored).unwrap();
        extract_restore(&zipfile,&restored,&server).unwrap();
        assert_eq!(fs::read(restored.join("world/region/r.0.0.mca")).unwrap(),b"hello world");
        assert!(extract_restore(&zipfile,&restored,&server).is_err());
        fs::remove_file(zipfile).unwrap();fs::remove_dir_all(root).unwrap();fs::remove_dir_all(restored).unwrap();
    }
}
