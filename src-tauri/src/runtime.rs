use crate::lifecycle::{self,Session,Observation,Managed};
use crate::{model::{ArchivedServer,Server},storage,AppState};
use serde::Serialize;
use std::{fs,io::{BufRead,BufReader,Write},path::Path,process::{Command,Stdio},sync::atomic::Ordering,thread,time::{Duration,SystemTime,UNIX_EPOCH}};
use tauri::{AppHandle,Emitter,Manager,State};

const CONSOLE_HISTORY_LIMIT:usize=2000;
const CONSOLE_MAX_LINE_CHARS:usize=16384;

/// Each event is kept in a bounded in-memory buffer, allowing the UI to catch up
/// after tab switches or a delayed subscription. History is session-only.
#[derive(Serialize,Clone)]
pub struct ConsoleLine {
    pub id:String,
    pub line:String,
    pub stream:String,
    pub sequence:u64,
    pub timestamp_ms:u64,
}

pub(crate) fn publish_console(app:&AppHandle,id:&str,stream:&str,message:&str){
    publish_line(app,id,stream,message,None);
}
fn publish_line(app:&AppHandle,id:&str,stream:&str,message:&str,owner:Option<Session>){
    let state=app.state::<AppState>();
    let event=ConsoleLine{
        id:id.to_owned(),
        line:message.chars().take(CONSOLE_MAX_LINE_CHARS).collect(),
        stream:stream.to_owned(),
        sequence:state.console_sequence.fetch_add(1,Ordering::Relaxed)+1,
        timestamp_ms:SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64,
    };
    // Reserve the sequence before checking ownership, so delayed old lines
    // can never enter the next session's diagnostic window.
    if let Some(session)=owner {
        if !state.processes.lock().is_ok_and(|p|p.get(id).is_some_and(|c|c.session==session)){return;}
    }
    if let Ok(mut all)=state.console_history.lock(){
        let history=all.entry(id.to_owned()).or_default();
        history.push_back(event.clone());
        while history.len()>CONSOLE_HISTORY_LIMIT { history.pop_front(); }
    }
    let _=app.emit("mobs:console",event);
}
fn emit_pipe(app:AppHandle,id:String,session:Session,stream:&'static str,reader:impl std::io::Read+Send+'static){
    thread::spawn(move || {
        // BufReader consumes the process pipe continuously; the UI never blocks Java.
        for line in BufReader::new(reader).lines(){
            match line {Ok(text)=>{
                crate::players::observe_server_output(&app,&id,session,&text);
                publish_line(&app,&id,stream,&text,Some(session));
            },Err(error)=>{
                publish_line(&app,&id,"system",&format!("Log stream ended with an error: {error}"),Some(session));
                break;
            }}
        }
    });
}

#[tauri::command]
pub fn get_console_history(state:State<'_,AppState>,id:String)->Result<Vec<ConsoleLine>,String>{
    storage::get(&*state.db.lock().map_err(|_|"Database busy".to_string())?,&id)?;
    let histories=state.console_history.lock().map_err(|_|"Console history busy".to_string())?;
    Ok(histories.get(&id).map(|lines|lines.iter().cloned().collect()).unwrap_or_default())
}
#[tauri::command]
pub fn clear_console_history(state:State<'_,AppState>,id:String)->Result<(),String>{
    storage::get(&*state.db.lock().map_err(|_|"Database busy".to_string())?,&id)?;
    state.console_history.lock().map_err(|_|"Console history busy".to_string())?.remove(&id);
    Ok(())
}
fn launch_args(server:&Server, cmd:&mut Command, prefs:&crate::launch_preferences::ServerLaunchArguments)->Result<(),String>{
    let target=Path::new(&server.folder).join(&server.launch_target);
    if !target.is_file(){return Err("Sunucu başlatma dosyası bulunamadı".into());}
    // Java argument files are read by Java, not interpreted by a shell.
    let (jvm_tokens,server_tokens)=crate::launch_preferences::validated_tokens(&prefs.jvm_args,&prefs.server_args)?;
    cmd.arg("-Xms512M").arg(format!("-Xmx{}M",server.memory_mb));
    // JVM flags must come BEFORE the immutable MOBS-managed entrypoint.
    cmd.args(jvm_tokens);
    match server.launch_kind.as_str(){
        "jar"=>{cmd.arg("-jar").arg(&target);},
        "args"=>{cmd.arg(format!("@{}",server.launch_target));},
        _=>return Err("Desteklenmeyen sunucu başlatma biçimi".into()),
    }
    let has_nogui=server_tokens.iter().any(|token|token=="nogui"||token=="--nogui");
    cmd.args(server_tokens);
    if server.loader!="velocity"&&!has_nogui {cmd.arg("nogui");}
    Ok(())
}
#[tauri::command]
pub fn list_servers(state:State<'_,AppState>)->Result<Vec<Server>,String>{
    storage::all(&*state.db.lock().map_err(|_|"Veritabanı meşgul".to_string())?)
}

#[derive(Clone,Serialize)]
pub struct ServerExitReport {
    pub server_id:String,
    pub pid:u32,
    pub exit_code:Option<i32>,
    pub unexpected:bool,
    pub reason:String,
    pub timestamp_ms:u64,
}

fn diagnose_exit(lines:&[ConsoleLine])->&'static str {
    for event in lines.iter().rev().take(120){
        let lower=event.line.to_ascii_lowercase();
        if lower.contains("outofmemoryerror")||lower.contains("gc overhead limit exceeded")||lower.contains("could not reserve enough space") {return "memory";}
        if lower.contains("failed to bind to port")||lower.contains("address already in use")||lower.contains("bindexception") {return "port";}
        if lower.contains("unsupportedclassversionerror")||lower.contains("has been compiled by a more recent version") {return "java";}
        if lower.contains("accessdeniedexception")||lower.contains("permission denied") {return "permission";}
    }
    "unknown"
}

#[tauri::command]
pub fn get_server_exit_reports(state:State<'_,AppState>)->Result<Vec<ServerExitReport>,String>{
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    storage::exit_reports(&db)
}
#[tauri::command]
pub fn clear_server_exit_report(state:State<'_,AppState>,id:String)->Result<(),String>{
    storage::get(&*state.db.lock().map_err(|_|"Database busy".to_string())?,&id)?;
    {
        let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
        storage::delete_exit_report(&db,&id)?;
    }
    state.exit_reports.lock().map_err(|_|"Exit report busy".to_string())?.remove(&id);
    Ok(())
}
#[tauri::command]
pub async fn update_server_java_path(app:AppHandle,id:String,java_path:String)->Result<Server,String>{
    let path=java_path.trim();
    if path.is_empty() || path.len()>4096 || path.chars().any(|ch|ch=='\0'||ch=='\r'||ch=='\n'){
        return Err("Invalid Java executable path".into());
    }
    let state=app.state::<AppState>();
    let server={
        let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
        storage::get(&db,&id)?
    };
    let updated=Server{java_path:path.into(),..server};
    let report=crate::java::check_server(&state.http,&state.data_dir,&updated).await;
    match report.status.as_str(){
        "compatible"=>{},
        "missing"=>return Err(format!("MOBS_ERR:JAVA_NOT_FOUND:{}",report.detail)),
        "too_old"=>return Err(format!("MOBS_ERR:JAVA_INCOMPATIBLE:{}",report.detail)),
        _=>return Err(format!("MOBS_ERR:JAVA_UNKNOWN:{}",report.detail)),
    }
    let _file_guard=state.backup_lock.try_lock().map_err(|_|"File operations busy".to_string())?;
    // Do not alter the executable path of a managed running process.
    if state.processes.lock().map_err(|_|"Process lock busy".to_string())?.contains_key(&id){
        return Err("Stop this server before changing Java".into());
    }
    {
        let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
        storage::set_server_java_path(&db,&id,path)?;
    }
    Ok(updated)
}
#[tauri::command]
pub async fn server_java_compatibility(app:AppHandle,id:String)->Result<crate::java::JavaCompatibility,String>{
    let state=app.state::<AppState>();
    let server={
        let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
        storage::get(&db,&id)?
    };
    Ok(crate::java::check_server(&state.http,&state.data_dir,&server).await)
}
fn report_crash(app:&AppHandle,id:&str,session:Session,status:std::process::ExitStatus){
    let state=app.state::<AppState>();
    let pid=session.pid;
    let start_sequence=session.start;
    thread::sleep(Duration::from_millis(75)); // collect final stderr lines off the command thread
    let current_lines=state.console_history.lock().ok().and_then(|all|all.get(id)
        .map(|lines|lines.iter().filter(|line|line.sequence>=start_sequence).cloned().collect::<Vec<_>>()))
        .unwrap_or_default();
    let report=ServerExitReport{server_id:id.into(),pid,exit_code:status.code(),unexpected:true,
        reason:diagnose_exit(&current_lines).into(),
        timestamp_ms:SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64};
    if let Ok(db)=state.db.lock(){
        if let Err(error)=storage::record_exit_report(&db,&report){
            publish_console(app,id,"system",&format!("Exit report persistence failed: {error}"));
        }
    }
    if let Ok(mut reports)=state.exit_reports.lock(){reports.insert(id.into(),report.clone());}
    let _=app.emit("mobs:server-exit",report);
    publish_console(app,id,"system","Unexpected server exit detected; see server diagnostics");
}

fn finalize_server_exit(app:AppHandle,id:String,exit:lifecycle::Exit){
    let state=app.state::<AppState>();
    let session=exit.session;
    let status=exit.status;
    let backup_result=std::cell::RefCell::new(Ok(()));
    let unexpected=exit.unexpected;
    exit.finish(&state.processes,
        || {
            crate::players::reset_player_tracking(&state,&id,session);
            publish_console(&app,&id,"system",&format!("Minecraft server exited ({status})"));
        },
        || {
            let task=tauri::async_runtime::spawn(crate::playit::on_server_exited(app.clone(),id.clone()));
            move || {let _=tauri::async_runtime::block_on(task);}
        },
        || { *backup_result.borrow_mut()=crate::backups::on_clean_server_stop(&app,&id,session); },
        || report_crash(&app,&id,session,status),
    );
    let outcome=if unexpected {Err("MOBS_RESTART_CRASH".into())}
        else {backup_result.into_inner().map_err(|e|format!("MOBS_RESTART_BACKUP:{e}"))};
    state.restarts.record_exit(&id,session,outcome);

}

/// All observers compete for one exit claim. No lock crosses the worker boundary.
pub(crate) fn observe_process(app:&AppHandle,id:&str,expected:Option<Session>)->Result<Option<Session>,String>{
    let state=app.state::<AppState>();
    match lifecycle::observe(&state.processes,id,expected,|child|child.try_wait())? {
        Observation::Live(session)=>Ok(Some(session)),
        Observation::Gone=>Ok(None),
        Observation::Exited(exit)=>{
            let (app,id)=(app.clone(),id.to_string());
            thread::spawn(move||finalize_server_exit(app,id,exit));
            Ok(None)
        }
    }
}

fn watch_requested_stop(app:AppHandle,id:String,session:Session){
    thread::spawn(move||{
        for _ in 0..600 {
            thread::sleep(Duration::from_secs(1));
            if matches!(observe_process(&app,&id,Some(session)),Ok(None)){return;}
        }
        lifecycle::expire_stop(&app.state::<AppState>().processes,&id,session);
    });
}

fn watch_managed_process(app:AppHandle,id:String,session:Session){
    thread::spawn(move||loop{
        thread::sleep(Duration::from_millis(900));
        match observe_process(&app,&id,Some(session)){
            Ok(None)=>return,
            Ok(Some(_))=>{},
            Err(e)=>publish_line(&app,&id,"system",&format!("Process watcher error: {e}"),Some(session)),
        }
    });
}

#[tauri::command]
pub fn server_status(app:AppHandle,id:String)->Result<bool,String>{
    Ok(observe_process(&app,&id,None)?.is_some())
}
#[tauri::command]
pub async fn start_server(app:AppHandle,id:String)->Result<(),String>{
    start_server_impl(app,id,None).await
}

async fn start_server_impl(app:AppHandle,id:String,restart_token:Option<&str>)->Result<(),String>{
    let state=app.state::<AppState>();
    if restart_token.is_none(){state.restarts.check_manual(&id)?;}
    // Do not race the stop watcher or its pending backup, even before it claims backup_lock.
    lifecycle::ensure_idle(&state.processes,&id)?;
    let server=storage::get(&*state.db.lock().map_err(|_|"Veritabanı meşgul".to_string())?,&id)?;
    // No process or backup lock may be held across this asynchronous lookup.
    let java_check=crate::java::check_server(&state.http,&state.data_dir,&server).await;
    match java_check.status.as_str() {
        "compatible"=>{},
        "missing"=>return Err(format!("MOBS_ERR:JAVA_NOT_FOUND:{}",java_check.detail)),
        "too_old"=>return Err(format!("MOBS_ERR:JAVA_INCOMPATIBLE:{}",java_check.detail)),
        _=>return Err(format!("MOBS_ERR:JAVA_UNKNOWN:{}",java_check.detail)),
    }
    let _file_guard=if let Some(token)=restart_token {
        // Wait for the global file lock without holding the process mutex.
        // Cancellation can interrupt this wait.
        tokio::select! {
            guard=state.backup_lock.lock()=>guard,
            _=wait_restart_canceled(&state,&id,token)=>return Err("MOBS_RESTART_CANCELED".into()),
        }
    }else{
        state.backup_lock.try_lock().map_err(|_|"File operations busy".to_string())?
    };
    lifecycle::ensure_idle(&state.processes,&id)?;
    {
        let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
        let latest=storage::get(&db,&id)?;
        if latest.java_path!=server.java_path || latest.game_version!=server.game_version {
            return Err("Server Java settings changed during preflight; retry starting".into());
        }
    }
    let root=Path::new(&server.folder);
    if !root.is_dir() {return Err("Sunucu klasörü bulunamadı".into());}
    if server.loader!="velocity" {
        let eula=fs::read_to_string(root.join("eula.txt")).unwrap_or_default();
        if !eula.lines().any(|l|l.trim()=="eula=true"){return Err("Minecraft EULA kabul edilmemiş".into());}
    }
    // With backup_lock held, this snapshot cannot race a UI
    // preference save. The same logic is used by server auto-start.
    let launch_prefs={
        let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
        storage::server_launch_arguments(&db,&id)?
    };
    let mut command=Command::new(&server.java_path);
    command.current_dir(root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    launch_args(&server,&mut command,&launch_prefs)?;
    state.restarts.authorize_launch(&id,restart_token)?;
    let mut child=command.spawn().map_err(|e|format!("Java sunucusu başlatılamadı: {e}"))?;
    let pid=child.id();
    let session=Session{pid,start:state.console_sequence.fetch_add(1,Ordering::Relaxed)+1};
    let stdout=child.stdout.take();
    let stderr=child.stderr.take();
    let input=child.stdin.take();
    let child=Managed::new(child,session,input);
    crate::players::begin_player_tracking(&state,&id,session);
    // backup_lock serializes all starts. Only registration needs the map lock.
    let mut processes=state.processes.lock().unwrap_or_else(|e|e.into_inner());
    processes.insert(id.clone(),child);
    drop(processes);
    if let Some(stdout)=stdout{emit_pipe(app.clone(),id.clone(),session,"stdout",stdout);}
    if let Some(stderr)=stderr{emit_pipe(app.clone(),id.clone(),session,"stderr",stderr);}
    publish_console(&app,&id,"system","Managed Java process started");
    watch_managed_process(app.clone(),id.clone(),session);
    // Never make Minecraft startup wait for a global playit service operation.
    tauri::async_runtime::spawn(crate::playit::on_server_started(app.clone(),id,session));
    Ok(())
}
#[tauri::command]
pub fn send_command(app:AppHandle,state:State<'_,AppState>,id:String,command:String)->Result<(),String>{
    if command.is_empty()||command.len()>2048||command.chars().any(|c|c=='\r'||c=='\n'||c=='\0'){return Err("Geçersiz konsol komutu".into());}
    let server=storage::get(&*state.db.lock().map_err(|_|"Database busy".to_string())?,&id)?;
    // A normal 'stop' typed into MOBS's console is intentional too.
    // Without recording the PID it would incorrectly appear as a crash.
    let stopping=if server.loader=="velocity"{
        matches!(command.trim(),"shutdown"|"/shutdown"|"end"|"/end")
    }else{matches!(command.trim(),"stop"|"/stop")};
    write_console(app,&state,id,format!("{command}\n").as_bytes(),stopping)
}

fn write_console(app:AppHandle,state:&AppState,id:String,bytes:&[u8],stopping:bool)->Result<(),String>{
    let requested=lifecycle::with_input(&state.processes,&id,stopping,|stdin,_|{
        stdin.write_all(bytes).and_then(|_|stdin.flush()).map_err(|e|e.to_string())
    })?;
    if let Some(session)=requested {watch_requested_stop(app,id,session);}
    Ok(())
}
#[tauri::command]
pub fn stop_server(app:AppHandle,state:State<'_,AppState>,id:String)->Result<(),String>{
    let server=storage::get(&*state.db.lock().map_err(|_|"Database busy".to_string())?,&id)?;
    write_console(app,&state,id,if server.loader=="velocity"{b"shutdown\n"}else{b"stop\n"},true)
}
#[tauri::command]
pub fn begin_server_restart(app:AppHandle,id:String)->Result<String,String>{
    let state=app.state::<AppState>();
    let token={
        let mut entries=state.processes.lock().map_err(|_|"Process lock failed")?;
        let child=entries.get_mut(&id).ok_or("Server is not running")?;
        if !child.restartable()? {return Err("Server is not running".into());}
        state.restarts.begin(&id,child.session)?
    };
    // Release abandoned IPC reservations (e.g. a webview closed before claim).
    let (handle,id,expiry)=(app.clone(),id,token.clone());
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(30)).await;
        handle.state::<AppState>().restarts.expire_unclaimed(&id,&expiry);
    });
    Ok(token)
}

async fn wait_restart_canceled(state:&AppState,id:&str,token:&str){
    loop{
        if state.restarts.decision(id,token,false,0)==crate::restart::Decision::Canceled {return;}
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

#[tauri::command]
pub fn cancel_server_restart(state:State<'_,AppState>,id:String,token:String)->bool{
    state.restarts.cancel(&id,&token)
}

#[tauri::command]
pub async fn complete_server_restart(app:AppHandle,id:String,token:String)->Result<(),String>{
    use crate::restart::Decision;
    let state=app.state::<AppState>();
    let claim=state.restarts.claim(&id,&token)?;
    let session=claim.session;
    // Blocking stdin is confined to a worker and bound to the original session.
    let (handle,server_id,request)=(app.clone(),id.clone(),token.clone());
    let stop=tauri::async_runtime::spawn_blocking(move||{
        let state=handle.state::<AppState>();
        if state.restarts.decision(&server_id,&request,false,0)==Decision::Canceled{return Err("MOBS_RESTART_CANCELED".into());}
        let server=storage::get(&*state.db.lock().map_err(|_|"Database busy")?,&server_id)?;
        let requested=lifecycle::with_owned_input(&state.processes,&server_id,Some(session),true,|stdin,_|{
            if state.restarts.decision(&server_id,&request,false,0)==Decision::Canceled{return Err("MOBS_RESTART_CANCELED".into());}
            stdin.write_all(if server.loader=="velocity"{b"shutdown\n"}else{b"stop\n"})
                .and_then(|_|stdin.flush()).map_err(|e|e.to_string())
        })?;
        if let Some(session)=requested{watch_requested_stop(handle.clone(),server_id,session);}
        Ok::<(),String>(())
    });
    tokio::select!{
        result=stop=>result.map_err(|e|e.to_string())??,
        _=wait_restart_canceled(&state,&id,&token)=>return Err("MOBS_RESTART_CANCELED".into()),
    }
    let started=std::time::Instant::now();
    loop{
        let live=observe_process(&app,&id,Some(session))?.is_some();
        match state.restarts.decision(&id,&token,live,started.elapsed().as_secs()){
            Decision::Ready=>break,
            Decision::Failed(e)=>return Err(e),
            Decision::Canceled=>return Err("MOBS_RESTART_CANCELED".into()),
            Decision::TimedOut=>return Err("MOBS_RESTART_TIMEOUT".into()),
            Decision::Wait=>tokio::time::sleep(Duration::from_millis(250)).await,
        }
    }
    // Java preflight is asynchronous. Cancellation also wins here, before the
    // final authorization immediately preceding spawn.
    tokio::select!{
        result=start_server_impl(app.clone(),id.clone(),Some(&token))=>result,
        _=wait_restart_canceled(&state,&id,&token)=>Err("MOBS_RESTART_CANCELED".into()),
    }
}

#[tauri::command]
pub fn open_server_folder(state:State<'_,AppState>,id:String)->Result<(),String>{
    let server=storage::get(&*state.db.lock().map_err(|_|"Veritabanı meşgul".to_string())?,&id)?;
    let mut command=if cfg!(windows){let mut c=Command::new("explorer");c.arg(&server.folder);c}else{let mut c=Command::new("xdg-open");c.arg(&server.folder);c};
    command.spawn().map_err(|e|format!("Klasör açılamadı: {e}"))?;
    Ok(())
}
#[derive(Serialize)]
pub struct RemovedServer { pub archived_path: Option<String> }

// Require a registered server directory and reject broad or overlapping deletion targets.
fn verify_permanent_target(state:&AppState,server:&Server)->Result<std::path::PathBuf,String>{
    let path=Path::new(&server.folder);
    if path.is_symlink() || !path.is_dir(){return Err("Server directory is missing or symbolic link".into());}
    let real=fs::canonicalize(path).map_err(|e|e.to_string())?;
    if real.parent().is_none() {return Err("Cannot delete a disk root".into());}
    for protected in [dirs::home_dir(),Some(state.data_dir.clone()),std::env::current_dir().ok()].into_iter().flatten(){
        if let Ok(dir)=fs::canonicalize(protected){
            // Deleting ancestors of the application, home, or process directory is forbidden.
            if dir.starts_with(&real) || real==dir {return Err("Protected directory cannot be deleted".into());}
        }
    }
    if !real.join("server.properties").is_file() && !real.join("eula.txt").is_file() &&
        !(server.loader=="velocity" && real.join("velocity.jar").is_file()){
        return Err("Deletion refused: server directory lacks a Minecraft server marker".into());
    }
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    for other in storage::all(&db)? {
        if other.id==server.id{continue;}
        if let Ok(path)=fs::canonicalize(&other.folder){
            if path.starts_with(&real) || real.starts_with(&path){return Err("Another managed server overlaps this folder".into());}
        }
    }
    let backup_root=state.data_dir.join("backups");
    if let Ok(p)=fs::canonicalize(backup_root) {if p.starts_with(&real){return Err("Cannot delete a directory containing MOBS backups".into());}}
    Ok(real)
}

/// Never recursively deletes user files. Can unregister, or move the directory to a reversible sibling archive.
#[tauri::command]
pub fn delete_server(state:State<'_,AppState>,id:String,confirmation:String,archive_files:bool,delete_files:Option<bool>,confirm_path:Option<String>)->Result<RemovedServer,String>{
    let _file_guard=state.backup_lock.try_lock().map_err(|_|"File operations busy".to_string())?;
    let server=storage::get(&*state.db.lock().map_err(|_|"Database locked".to_string())?,&id)?;
    if confirmation!=server.name { return Err("Type the exact server name to confirm".into()); }
    // backup_lock serializes file operations with start, including registration.
    state.restarts.check_manual(&id)?;
    lifecycle::ensure_idle(&state.processes,&id)?;
    let permanent=delete_files.unwrap_or(false);
    if permanent && archive_files{return Err("Conflicting deletion modes".into());}
    let path=Path::new(&server.folder);
    if permanent {
        let real=verify_permanent_target(&state,&server)?;
        if confirm_path.as_deref()!=Some(real.to_string_lossy().as_ref()) {
            return Err(format!("Exact canonical folder path confirmation required: {}",real.display()));
        }
        let parent=real.parent().ok_or("Unsafe deletion location")?;
        let base=real.file_name().and_then(|v|v.to_str()).ok_or("Invalid directory name")?;
        let staged=parent.join(format!(".{base}.mobs-deleting-{}",uuid::Uuid::new_v4()));
        // Acquire the DB connection before touching user files. The guard also
        // keeps the connection alive across the staged deletion transaction.
        let db = state.db.lock().map_err(|_| "Database locked".to_string())?;
        // Rename first so a database failure can be rolled back without deleting files.
        fs::rename(&real, &staged).map_err(|e| format!("Cannot stage deletion: {e}"))?;
        if let Err(e) = storage::delete(&*db, &id) {
            if let Err(rollback) = fs::rename(&staged, &real) {
                return Err(format!(
                    "Database error: {e}; restore files manually from {}: {rollback}",
                    staged.display()
                ));
            }
            return Err(e);
        }
        drop(db);
        // At this point the user explicitly confirmed both name and full path.
        // On partial filesystem failure return the exact recovery path; never claim full success.
        fs::remove_dir_all(&staged).map_err(|e|format!("Server record removed, but some files remain at {}: {e}",staged.display()))?;
        return Ok(RemovedServer{archived_path:None});
    }
    let mut moved=None;
    if archive_files {
        if path.is_symlink() || !path.is_dir() {return Err("Server directory missing or symbolic link".into());}
        let real=fs::canonicalize(path).map_err(|e|e.to_string())?;
        let parent=real.parent().ok_or("Unsafe server directory")?;
        if real==parent || Some(real.as_path())==dirs::home_dir().as_deref(){return Err("Cannot archive this directory".into());}
        // No data loss: a rename is reversible, and the archive is kept beside the original.
        let name=real.file_name().and_then(|n|n.to_str()).ok_or("Invalid folder name")?;
        let archive=parent.join(format!(".{name}.mobs-archived-{}",uuid::Uuid::new_v4()));
        fs::rename(&real,&archive).map_err(|e|format!("Cannot archive folder: {e}"))?;
        moved=Some((real,archive));
    }
    let delete_result=if let Some((_,archived))=&moved {
        storage::archive(&*state.db.lock().map_err(|_|"Database locked".to_string())?,&server,archived)
    } else {
        storage::delete(&*state.db.lock().map_err(|_|"Database locked".to_string())?,&id)
    };
    if let Err(e)=delete_result {
        if let Some((original,archived))=&moved { let _=fs::rename(archived,original); }
        return Err(e);
    }
    Ok(RemovedServer{archived_path:moved.map(|(_,p)|p.to_string_lossy().into_owned())})
}

#[tauri::command]
pub fn list_archived_servers(state:State<'_,AppState>)->Result<Vec<ArchivedServer>,String>{
    storage::archived(&*state.db.lock().map_err(|_|"Database locked".to_string())?)
}

/// Restore a folder and its original DB record. Refuses to replace any existing path.
#[tauri::command]
pub fn restore_archived_server(state:State<'_,AppState>,id:String)->Result<Server,String>{
    let _file_guard=state.backup_lock.try_lock().map_err(|_|"File operations busy".to_string())?;
    state.restarts.check_manual(&id)?;
    lifecycle::ensure_idle(&state.processes,&id)?;
    let db=state.db.lock().map_err(|_|"Database locked".to_string())?;
    let (entry,server)=storage::archived_record(&db,&id)?;
    let original=Path::new(&entry.original_path);
    let archived=Path::new(&entry.archived_path);
    if original.exists() || original.symlink_metadata().is_ok(){
        return Err("Original server path is occupied; restore refused".into());
    }
    if archived.is_symlink() || !archived.is_dir(){return Err("Archive folder is missing or a symbolic link".into());}
    let parent=original.parent().ok_or("Invalid original server path")?;
    let canonical_parent=fs::canonicalize(parent).map_err(|e|e.to_string())?;
    let canonical_archive=fs::canonicalize(archived).map_err(|e|e.to_string())?;
    if canonical_archive.parent()!=Some(canonical_parent.as_path()) ||
       !archived.file_name().and_then(|n|n.to_str()).unwrap_or("").contains(".mobs-archived-") {
        return Err("Archive folder is not beside the original directory".into());
    }
    fs::rename(archived,original).map_err(|e|format!("Cannot restore folder: {e}"))?;
    if let Err(e)=storage::restore_archived(&db,&id,&server){
        let rollback=fs::rename(original,archived);
        return Err(match rollback {Ok(())=>format!("Database restore failed; folder rolled back: {e}"),
            Err(e2)=>format!("Database restore failed: {e}; folder rollback failed: {e2}")});
    }
    Ok(server)
}

#[cfg(test)] mod tests {
 use super::*;
 #[test] fn known_launch_format_must_exist(){let server=Server{id:"1".into(),name:"test".into(),folder:"/unlikely/mobs/missing".into(),game_version:"26.3".into(),loader:"fabric".into(),loader_version:"1".into(),java_path:"java".into(),memory_mb:1024,launch_kind:"jar".into(),launch_target:"missing.jar".into()};assert!(launch_args(&server,&mut Command::new("java"),&crate::launch_preferences::ServerLaunchArguments::default()).is_err());}

 fn test_server(root:&Path,loader:&str,kind:&str,target:&str)->Server {
     Server{id:"test-id".into(),name:"test".into(),folder:root.to_string_lossy().to_string(),
         game_version:"1.21.4".into(),loader:loader.into(),loader_version:"1".into(),
         java_path:"java".into(),memory_mb:2048,launch_kind:kind.into(),launch_target:target.into()}
 }
 fn with_fixture(test:impl FnOnce(&Path)){
     let root=std::env::temp_dir().join(format!("mobs-launch-args-test-{}",uuid::Uuid::new_v4()));
     fs::create_dir(&root).unwrap();
     test(&root);
     fs::remove_dir_all(root).unwrap();
 }
 #[test] fn jar_args_are_after_launcher_and_jvm_flags_before_it(){
     with_fixture(|root|{
         fs::write(root.join("server.jar"),b"test stub").unwrap();
         let server=test_server(root,"paper","jar","server.jar");
         let mut cmd=Command::new("java");
         let prefs=crate::launch_preferences::ServerLaunchArguments{server_id:server.id.clone(),
             jvm_args:"-XX:+UseG1GC -Dname=\"hello world\"".into(),server_args:"--some-option one".into()};
         launch_args(&server,&mut cmd,&prefs).unwrap();
         let args=cmd.get_args().map(|s|s.to_string_lossy().into_owned()).collect::<Vec<_>>();
         assert_eq!(args[..5].iter().map(String::as_str).collect::<Vec<_>>(),
             vec!["-Xms512M","-Xmx2048M","-XX:+UseG1GC","-Dname=hello world","-jar"]);
         let jar_path=root.join("server.jar").to_string_lossy().into_owned();
         assert_eq!(args[5],jar_path);
         assert_eq!(args[6..].iter().map(String::as_str).collect::<Vec<_>>(),
             vec!["--some-option","one","nogui"]);
     });
 }
 #[test] fn neoforge_argument_file_and_velocity_preserve_their_launch_forms(){
     with_fixture(|root|{
         fs::write(root.join("unix_args.txt"),b"test stub").unwrap();
         fs::write(root.join("velocity.jar"),b"test stub").unwrap();
         let mut cmd=Command::new("java");
         let forge=test_server(root,"neoforge","args","unix_args.txt");
         launch_args(&forge,&mut cmd,&crate::launch_preferences::ServerLaunchArguments{
             server_id:forge.id.clone(),jvm_args:"-XX:+UseG1GC".into(),server_args:"nogui".into()
         }).unwrap();
         let args=cmd.get_args().map(|s|s.to_string_lossy().into_owned()).collect::<Vec<_>>();
         assert_eq!(args.iter().map(String::as_str).collect::<Vec<_>>(),
             vec!["-Xms512M","-Xmx2048M","-XX:+UseG1GC","@unix_args.txt","nogui"]);
         let mut velocity_cmd=Command::new("java");
         let velocity=test_server(root,"velocity","jar","velocity.jar");
         launch_args(&velocity,&mut velocity_cmd,&crate::launch_preferences::ServerLaunchArguments::default()).unwrap();
         assert!(!velocity_cmd.get_args().any(|arg|arg.to_string_lossy()=="nogui"));
     });
 }
}
