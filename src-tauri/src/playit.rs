//! Opt-in integration with the separately installed, official playit.gg CLI.
//! We do not bundle an agent, store account secrets, create tunnels through an
//! undocumented API, or report that a public tunnel is live without evidence.
use std::{path::Path, process::Stdio, time::Duration};
use tauri::{AppHandle, Manager};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;
use tauri::State;
use tokio::{process::Command, time::timeout};
use crate::{storage, model::Settings, AppState};

#[derive(Serialize)]
pub struct ServerLink {
    pub server_id: String,
    pub local_port: Option<u16>,
    pub public_address: String,
    pub online_mode: Option<bool>,
    pub whitelist: Option<bool>,
}

#[derive(Serialize)]
pub struct AgentStatus {
    pub available: bool,
    /// checked => only CLI or service manager answered.
    /// requested => a control command completed.
    /// unavailable => agent or service manager not usable.
    pub state: &'static str,
    pub message: String,
    pub control_mode: String,
    pub detected_service: String,
    pub status_command: String,
    pub start_command: String,
    pub stop_command: String,
    pub restart_command: String,
    pub log_command: String,
    pub cli_version: String,
}

#[derive(Serialize)]
pub struct AgentLogTail {
    pub available: bool,
    pub mode: String,
    pub command: String,
    pub message: String,
    pub lines: Vec<String>,
}

#[derive(Serialize)]
pub struct PublicStatus {
    pub source: String,
    pub queried_address: String,
    pub online: bool,
    pub host: String,
    pub port: u16,
    pub icon_data_url: Option<String>,
    pub motd_lines: Vec<String>,
    pub version_text: String,
    pub players_online: Option<u32>,
    pub players_max: Option<u32>,
    pub protocol_version: Option<i64>,
    pub software: String,
    pub eula_blocked: Option<bool>,
    pub srv_record: String,
    pub plugin_summary: Vec<String>,
    pub mod_summary: Vec<String>,
    pub latency_ms: Option<u32>,
    pub checked_at_ms: u64,
    pub error_kind: Option<String>,
    pub error_message: Option<String>,
    pub player_sample: Vec<String>,
}

#[derive(Clone)]
struct ExecTarget {
    executable: String,
    mode: String,
    service_name: String,
    cli_version: String,
    status_command: String,
    start_command: String,
    stop_command: String,
    restart_command: String,
    log_command: String,
}

#[derive(Clone, Copy)]
enum Action { Status, Start, Stop, Restart }

const DEFAULT_STATUS_TIMEOUT: Duration = Duration::from_secs(12);

impl Action {
    fn as_str(self) -> &'static str {
        match self { Action::Status => "status", Action::Start => "start", Action::Stop => "stop", Action::Restart => "restart" }
    }
}

fn setting_bool(data: &str, key: &str) -> Option<bool> {
    data.lines().filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .and_then(|(_, v)| match v.trim() {"true"=>Some(true),"false"=>Some(false),_=>None})
}
fn setting_port(data: &str) -> Option<u16> {
    data.lines().filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .find(|(k, _)| k.trim() == "server-port")
        .and_then(|(_, v)| v.trim().parse::<u16>().ok())
        .filter(|port| *port > 0)
}

/// A locally displayed server address, never used to connect or make HTTP requests
/// until the frontend explicitly asks for a public status lookup.
fn validate_address(address: &str) -> Result<String, String> {
    let trimmed=address.trim();
    if trimmed.is_empty() { return Ok(String::new()); }
    if trimmed.len()>253 || !trimmed.is_ascii() || trimmed.chars().any(|c| "/@?#\\".contains(c)) || trimmed.chars().any(char::is_whitespace) {
        return Err("Enter a plain host or host:port from the official playit dashboard".into());
    }
    let (host,port)=match trimmed.rsplit_once(':') {
        Some((host,port)) if !host.contains(':') => (host, Some(port)),
        Some(_) => return Err("IPv6 and URLs are not supported in this address field".into()),
        None => (trimmed,None),
    };
    if let Some(port)=port {
        if port.is_empty() || port.parse::<u16>().ok().filter(|n| *n>0).is_none(){return Err("Invalid public port".into());}
    }
    if host.is_empty() || host.len()>253 || host.starts_with('.') || host.ends_with('.') ||
        !host.split('.').all(|label| !label.is_empty() && label.len()<=63 &&
            !label.starts_with('-') && !label.ends_with('-') &&
            label.bytes().all(|b| b.is_ascii_alphanumeric() || b==b'-')) {
        return Err("Invalid public host name".into());
    }
    Ok(trimmed.to_string())
}

fn parse_host_port(address: &str) -> Result<(String, u16), String> {
    let valid = validate_address(address)?;
    let (host, port) = match valid.rsplit_once(':') {
        Some((host, port)) => (host.to_string(), port.parse::<u16>().map_err(|_| "Invalid public port".to_string())?),
        None => (valid, 25565),
    };
    Ok((host, port))
}

fn executable_path(input: &str) -> Result<String,String> {
    if input.trim()=="playit" {return Ok("playit".into());}
    let path=Path::new(input.trim());
    if !path.is_absolute() || !path.is_file(){
        return Err("Select an existing official playit executable using its absolute path".into());
    }
    // Accept distribution-provided symlinks such as /usr/bin/playit -> /opt/playit/playit.
    let canonical=path.canonicalize().map_err(|e|e.to_string())?;
    let name=canonical.file_name().and_then(|v|v.to_str()).ok_or("Invalid executable file name")?.to_ascii_lowercase();
    if !name.starts_with("playit") || name.contains(' ') || name.contains("..") ||
       (cfg!(windows) && !name.ends_with(".exe")) {
        return Err("Executable must be an official playit binary".into());
    }
    Ok(canonical.to_string_lossy().into_owned())
}

async fn run_capture(program: &str, args: &[&str], secs: u64) -> Result<(bool, String, String), String> {
    let mut cmd = Command::new(program);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    match timeout(Duration::from_secs(secs), cmd.output()).await {
        Ok(Ok(output)) => Ok((output.status.success(), String::from_utf8_lossy(&output.stdout).trim().to_string(), String::from_utf8_lossy(&output.stderr).trim().to_string())),
        Ok(Err(e)) if e.kind()==std::io::ErrorKind::NotFound => Ok((false, String::new(), String::new())),
        Ok(Err(e)) => Err(format!("Command execution failed: {e}")),
        Err(_) => Err(format!("Command timed out after {secs} seconds")),
    }
}

async fn detect_service(scope_arg: Option<&str>) -> Result<bool, String> {
    let mut args = Vec::new();
    if let Some(scope) = scope_arg { args.push(scope); }
    args.extend(["list-unit-files", "playit.service", "--no-legend", "--no-pager"]);
    let (ok, out, _err) = run_capture("systemctl", &args, 10).await?;
    if !ok { return Ok(false); }
    Ok(out.lines().any(|line| line.trim_start().starts_with("playit.service")))
}

async fn service_is_active(scope_arg: Option<&str>) -> Result<bool, String> {
    let mut args = Vec::new();
    if let Some(scope) = scope_arg { args.push(scope); }
    args.extend(["is-active", "playit.service"]);
    let (ok, out, _err) = run_capture("systemctl", &args, 10).await?;
    Ok(ok && out.trim()=="active")
}

async fn cli_version(executable: &str) -> String {
    match run_capture(executable, &["--version"], 10).await {
        Ok((true, out, _)) if !out.is_empty() => out.lines().next().unwrap_or_default().to_string(),
        _ => String::new(),
    }
}

async fn resolve_exec(executable: &str) -> Result<ExecTarget, String> {
    let executable = executable_path(executable)?;
    let version = cli_version(&executable).await;
    if cfg!(target_os = "linux") {
        let has_user = detect_service(Some("--user")).await.unwrap_or(false);
        if has_user {
            return Ok(ExecTarget {
                executable,
                mode: "systemd-user".into(),
                service_name: "playit.service".into(),
                cli_version: version,
                status_command: "systemctl --user status playit.service --no-pager".into(),
                start_command: "systemctl --user start playit.service".into(),
                stop_command: "systemctl --user stop playit.service".into(),
                restart_command: "systemctl --user restart playit.service".into(),
                log_command: "journalctl --user -u playit.service -n 80 --no-pager".into(),
            });
        }
        let has_system = detect_service(None).await.unwrap_or(false);
        if has_system {
            return Ok(ExecTarget {
                executable,
                mode: "systemd-system".into(),
                service_name: "playit.service".into(),
                cli_version: version,
                status_command: "systemctl status playit.service --no-pager".into(),
                start_command: "systemctl start playit.service".into(),
                stop_command: "systemctl stop playit.service".into(),
                restart_command: "systemctl restart playit.service".into(),
                log_command: "journalctl -u playit.service -n 80 --no-pager".into(),
            });
        }
    }
    Ok(ExecTarget {
        executable: executable.clone(),
        mode: "cli".into(),
        service_name: String::new(),
        cli_version: version,
        status_command: format!("{} status", executable),
        start_command: format!("{} start", executable),
        stop_command: format!("{} stop", executable),
        restart_command: format!("{} restart", executable),
        log_command: String::new(),
    })
}

async fn status_summary(target: &ExecTarget) -> Result<(bool, String), String> {
    match target.mode.as_str() {
        "systemd-user" => {
            let active = service_is_active(Some("--user")).await?;
            Ok((true, if active { "User service is active." } else { "User service is installed but inactive." }.into()))
        }
        "systemd-system" => {
            let active = service_is_active(None).await?;
            Ok((true, if active { "System service is active." } else { "System service is installed but inactive." }.into()))
        }
        _ => {
            let (ok, out, err) = run_capture(&target.executable, &["status"], DEFAULT_STATUS_TIMEOUT.as_secs()).await?;
            if ok {
                let msg = if !out.is_empty() { out } else { "CLI status command completed.".into() };
                Ok((true, msg))
            } else if !err.is_empty() {
                Ok((false, format!("CLI status command failed: {err}")))
            } else {
                Ok((false, "Agent not installed, inaccessible or CLI status failed.".into()))
            }
        }
    }
}

async fn run_control(target: &ExecTarget, action: Action) -> Result<(bool, String), String> {
    match target.mode.as_str() {
        "systemd-user" => {
            let args = ["--user", action.as_str(), "playit.service"];
            let (ok, out, err) = run_capture("systemctl", &args, 15).await?;
            let msg = if ok { out } else if !err.is_empty() { err } else { format!("systemctl --user {} returned a non-zero exit status", action.as_str()) };
            Ok((ok, msg))
        }
        "systemd-system" => {
            let args = [action.as_str(), "playit.service"];
            let (ok, out, err) = run_capture("systemctl", &args, 15).await?;
            let msg = if ok { out } else if !err.is_empty() { err } else { format!("systemctl {} returned a non-zero exit status", action.as_str()) };
            Ok((ok, msg))
        }
        _ => {
            let (ok, out, err) = run_capture(&target.executable, &[action.as_str()], 15).await?;
            let msg = if ok { out } else if !err.is_empty() { err } else { format!("playit {} returned a non-zero exit status", action.as_str()) };
            Ok((ok, msg))
        }
    }
}

async fn read_logs(target: &ExecTarget, lines: u32) -> Result<AgentLogTail, String> {
    let lines = lines.clamp(10, 200).to_string();
    match target.mode.as_str() {
        "systemd-user" => {
            let args = ["--user", "-u", "playit.service", "-n", &lines, "--no-pager"];
            let (ok, out, err) = run_capture("journalctl", &args, 15).await?;
            Ok(AgentLogTail {
                available: ok,
                mode: target.mode.clone(),
                command: target.log_command.clone(),
                message: if ok { "Recent logs loaded.".into() } else { if err.is_empty() { "Could not read logs.".into() } else { err } },
                lines: out.lines().map(|line| line.to_string()).collect(),
            })
        }
        "systemd-system" => {
            let args = ["-u", "playit.service", "-n", &lines, "--no-pager"];
            let (ok, out, err) = run_capture("journalctl", &args, 15).await?;
            Ok(AgentLogTail {
                available: ok,
                mode: target.mode.clone(),
                command: target.log_command.clone(),
                message: if ok { "Recent logs loaded.".into() } else { if err.is_empty() { "Could not read logs.".into() } else { err } },
                lines: out.lines().map(|line| line.to_string()).collect(),
            })
        }
        _ => Ok(AgentLogTail {
            available: false,
            mode: target.mode.clone(),
            command: target.log_command.clone(),
            message: "Recent log reading is only available for Linux services managed by systemd.".into(),
            lines: Vec::new(),
        })
    }
}

fn read_link(state: &AppState, server_id:String) -> Result<ServerLink,String> {
    let db=state.db.lock().map_err(|_|"Database locked".to_string())?;
    let server=storage::get(&*db,&server_id)?;
    let address=db.query_row("SELECT public_address FROM playit_server_links WHERE server_id=?1",params![server_id],|r|r.get(0))
        .optional().map_err(|e|e.to_string())?.unwrap_or_default();
    let config_path=Path::new(&server.folder).join("server.properties");
    let properties=match std::fs::symlink_metadata(&config_path) {
        Ok(meta) if meta.is_file() && !meta.file_type().is_symlink() && meta.len()<=256*1024 =>
            std::fs::read_to_string(config_path).unwrap_or_default(),
        _=>String::new(),
    };
    Ok(ServerLink{server_id:server.id,local_port:setting_port(&properties),
        public_address:address,online_mode:setting_bool(&properties,"online-mode"),whitelist:setting_bool(&properties,"white-list")})
}

#[tauri::command]
pub fn playit_server_link(state: State<'_, AppState>, server_id:String) -> Result<ServerLink,String> {
    read_link(&state,server_id)
}

#[tauri::command]
pub fn playit_save_address(state: State<'_, AppState>,server_id:String,public_address:String)->Result<ServerLink,String>{
    let address=validate_address(&public_address)?;
    {
        let db=state.db.lock().map_err(|_|"Database locked".to_string())?;
        storage::get(&*db,&server_id)?;
        db.execute("INSERT INTO playit_server_links (server_id,public_address) VALUES (?1,?2) ON CONFLICT(server_id) DO UPDATE SET public_address=excluded.public_address",params![server_id,address])
            .map_err(|e|e.to_string())?;
    }
    read_link(&state,server_id)
}

#[tauri::command]
pub async fn playit_agent_status(executable:String)->Result<AgentStatus,String>{
    let target = resolve_exec(&executable).await?;
    let (available, summary) = status_summary(&target).await?;
    Ok(AgentStatus{
        available,
        state: if available { "checked" } else { "unavailable" },
        message: summary,
        control_mode: target.mode,
        detected_service: target.service_name,
        status_command: target.status_command,
        start_command: target.start_command,
        stop_command: target.stop_command,
        restart_command: target.restart_command,
        log_command: target.log_command,
        cli_version: target.cli_version,
    })
}

#[tauri::command]
pub async fn playit_agent_control(state:State<'_,AppState>,server_id:String,executable:String,action:String,confirmed:bool)->Result<AgentStatus,String>{
    if !confirmed {return Err("Confirm that playit manages every configured tunnel on this device".into());}
    let action = match action.as_str() {
        "start" => Action::Start,
        "stop" => Action::Stop,
        "restart" => Action::Restart,
        "status" => Action::Status,
        _ => return Err("Unsupported playit action".into()),
    };
    let link=read_link(&state,server_id)?;
    if matches!(action, Action::Start | Action::Restart) && (link.online_mode!=Some(true) || link.local_port.is_none()) {
        return Err("Enable official Minecraft authentication and set a valid server-port before publishing".into());
    }
    let _guard=state.playit_control.try_lock().map_err(|_|"Another playit operation is in progress".to_string())?;
    let target = resolve_exec(&executable).await?;
    let (ok, message) = if matches!(action, Action::Status) { status_summary(&target).await? } else { run_control(&target, action).await? };
    if !ok {
        return Err(format!("playit control command failed: {message}"));
    }
    if matches!(action, Action::Start | Action::Stop | Action::Restart) {
        *state.playit_auto_owned.lock().map_err(|_|"Automation state busy".to_string())?=false;
        *state.playit_auto_owner_pid.lock().map_err(|_|"Automation state busy".to_string())?=None;
    }
    Ok(AgentStatus{available:true,state:"requested",message,
        control_mode:target.mode,detected_service:target.service_name,status_command:target.status_command,
        start_command:target.start_command,stop_command:target.stop_command,restart_command:target.restart_command,
        log_command:target.log_command,cli_version:target.cli_version})
}

#[tauri::command]
pub async fn playit_agent_logs(executable:String, lines:Option<u32>) -> Result<AgentLogTail, String> {
    let target = resolve_exec(&executable).await?;
    read_logs(&target, lines.unwrap_or(80)).await
}

#[tauri::command]
pub async fn playit_public_status(state: State<'_, AppState>, server_id:String, address:Option<String>) -> Result<PublicStatus, String> {
    let link = read_link(&state, server_id)?;
    let query = match address.as_deref().map(str::trim) {
        Some(value) if !value.is_empty() => validate_address(value)?,
        _ if !link.public_address.trim().is_empty() => validate_address(&link.public_address)?,
        _ => return Err("Save a public playit address first".into()),
    };
    let (host, port) = parse_host_port(&query)?;
    let explicit_port = query.contains(':');
    Ok(crate::minecraft_ping::query(query,host,port,explicit_port).await)
}


// Only Linux systemd services support unattended lifecycle automation in dev.5.
// Windows / portable agents keep their manual controls until their process API is tested.
#[derive(Serialize, Clone, Debug)]
pub struct AutoPolicy {
    pub server_id: String,
    pub auto_start: bool,
    pub auto_stop: bool,
    pub supported: bool,
}
#[derive(Serialize)]
pub struct AutoReport {
    pub server_id: String,
    pub last_event: String,
    pub started_by_mobs: bool,
}
fn load_auto_policy(state:&AppState,id:&str)->Result<AutoPolicy,String>{
    let db=state.db.lock().map_err(|_|"Database locked".to_string())?;
    storage::get(&db,id)?;
    let values=db.query_row("SELECT auto_start,auto_stop FROM playit_automation WHERE server_id=?1",
        params![id],|r|Ok((r.get::<_,bool>(0)?,r.get::<_,bool>(1)?)))
        .optional().map_err(|e|e.to_string())?.unwrap_or((false,false));
    Ok(AutoPolicy{server_id:id.to_string(),auto_start:values.0,auto_stop:values.1,supported:cfg!(target_os="linux")})
}
#[tauri::command]
pub fn playit_auto_policy(state:State<'_,AppState>,server_id:String)->Result<AutoPolicy,String>{
    load_auto_policy(&state,&server_id)
}
#[tauri::command]
pub fn playit_set_auto_policy(state:State<'_,AppState>,server_id:String,auto_start:bool,auto_stop:bool,confirmed:bool)->Result<AutoPolicy,String>{
    if (auto_start||auto_stop) && !cfg!(target_os="linux") {return Err("Automatic Playit control currently requires Linux systemd".into());}
    if auto_stop && !auto_start {return Err("Automatic stop requires automatic start".into());}
    if (auto_start||auto_stop) && !confirmed {return Err("Confirm that Playit controls a global service and may affect other tunnels".into());}
    let db=state.db.lock().map_err(|_|"Database locked".to_string())?;
    storage::get(&db,&server_id)?;
    db.execute("INSERT INTO playit_automation (server_id,auto_start,auto_stop) VALUES (?1,?2,?3) ON CONFLICT(server_id) DO UPDATE SET auto_start=excluded.auto_start,auto_stop=excluded.auto_stop",
        params![server_id,auto_start,auto_stop]).map_err(|e|e.to_string())?;
    Ok(AutoPolicy{server_id,auto_start,auto_stop,supported:cfg!(target_os="linux")})
}
#[tauri::command]
pub fn playit_auto_report(state:State<'_,AppState>,server_id:String)->Result<AutoReport,String>{
    load_auto_policy(&state,&server_id)?;
    let last_event=state.playit_auto_events.lock().map_err(|_|"Automation state busy".to_string())?.get(&server_id).cloned().unwrap_or_default();
    let started_by_mobs=*state.playit_auto_owned.lock().map_err(|_|"Automation state busy".to_string())?;
    Ok(AutoReport{server_id,last_event,started_by_mobs})
}
fn log_automation(app:&AppHandle,id:&str,message:&str){
    let state=app.state::<AppState>();
    if let Ok(mut reports)=state.playit_auto_events.lock(){reports.insert(id.to_string(),message.to_string());}
    crate::runtime::publish_console(app,id,"system",&format!("Playit automation: {message}"));
}
fn managed_server_running(state:&AppState,id:&str,session:crate::lifecycle::Session)->bool{
    state.processes.lock().ok().and_then(|mut p|p.get_mut(id).filter(|child|child.session==session).map(|child|child.try_wait().map(|status|status.is_none()).unwrap_or(false))).unwrap_or(false)
}
fn other_managed_server_running(state:&AppState)->bool{
    state.processes.lock().map(|mut p|p.values_mut().any(|child|child.try_wait().map(|s|s.is_none()).unwrap_or(true))).unwrap_or(true)
}
fn supports_automatic_service(target:&ExecTarget)->bool{
    matches!(target.mode.as_str(),"systemd-user"|"systemd-system")
}
async fn service_active_async(target:&ExecTarget)->Result<bool,String>{
    match target.mode.as_str(){
        "systemd-user" => service_is_active(Some("--user")).await,
        "systemd-system" => service_is_active(None).await,
        _ => Err("Playit automatic lifecycle requires a Linux systemd service".into()),
    }
}
// An auto-stop must not affect a service that was restarted outside MOBS.
async fn service_main_pid(target:&ExecTarget)->Result<Option<u32>,String>{
    let mut args=Vec::new();
    if target.mode=="systemd-user" {args.push("--user");}
    args.extend(["show","playit.service","--property=MainPID","--value"]);
    let (ok,out,err)=run_capture("systemctl",&args,10).await?;
    if !ok {return Err(format!("Cannot inspect playit MainPID: {err}"));}
    Ok(out.trim().parse::<u32>().ok().filter(|pid|*pid>0))
}
fn release_auto_ownership(state:&AppState)->Result<(),String>{
    *state.playit_auto_owned.lock().map_err(|_|"Automation state busy".to_string())?=false;
    *state.playit_auto_owner_pid.lock().map_err(|_|"Automation state busy".to_string())?=None;
    Ok(())
}
fn configured_executable(state:&AppState)->Result<String,String>{
    let settings:Settings=storage::read_settings(&state.data_dir)?;
    Ok(settings.playit_executable)
}
pub async fn on_server_started(app:AppHandle,id:String,session:crate::lifecycle::Session){
    let state=app.state::<AppState>();
    let policy=match load_auto_policy(&state,&id){Ok(policy)=>policy,Err(_)=>return};
    if !policy.auto_start {return;}
    let _guard=state.playit_control.lock().await;
    if !managed_server_running(&state,&id,session) {return;}
    let result=async {
        let link=read_link(&state,id.clone())?;
        if link.online_mode!=Some(true)||link.local_port.is_none(){return Err("online-mode=true and a valid server-port are required".to_string());}
        let target=resolve_exec(&configured_executable(&state)?).await?;
        // Check after slow service detection, in case the player stopped the server meanwhile.
        if !managed_server_running(&state,&id,session) {return Err("server stopped before Playit could be started".to_string());}
        if !supports_automatic_service(&target){return Err("Linux systemd service not detected; portable/Windows auto-control is unavailable".to_string());}
        if service_active_async(&target).await? {
            // If another program restarted the service, drop our stop permission.
            let active_pid=service_main_pid(&target).await.ok().flatten();
            let owned_pid=*state.playit_auto_owner_pid.lock().map_err(|_|"Automation state busy".to_string())?;
            if owned_pid.is_some() && active_pid!=owned_pid {release_auto_ownership(&state)?;}
            return Ok("Playit service already active; left untouched".to_string());
        }
        let (success,message)=run_control(&target,Action::Start).await?;
        if !success {return Err(format!("service start failed: {message}"));}
        if !service_active_async(&target).await? {return Err("start command completed but service is not active".into());}
        let active_pid=service_main_pid(&target).await.ok().flatten();
        if let Some(pid)=active_pid {
            *state.playit_auto_owned.lock().map_err(|_|"Automation state busy".to_string())?=true;
            *state.playit_auto_owner_pid.lock().map_err(|_|"Automation state busy".to_string())?=Some(pid);
            Ok("Playit service started by MOBS (tunnel connectivity not verified)".into())
        } else {
            release_auto_ownership(&state)?;
            Ok("Playit started, but its PID was not available; MOBS will not auto-stop it".into())
        }
    }.await;
    log_automation(&app,&id,&result.unwrap_or_else(|e|format!("start skipped: {e}")));
}
pub async fn on_server_exited(app:AppHandle,id:String){
    let state=app.state::<AppState>();
    let policy=match load_auto_policy(&state,&id){Ok(policy)=>policy,Err(_)=>return};
    if !policy.auto_stop {return;}
    let _guard=state.playit_control.lock().await;
    let result=async {
        if !*state.playit_auto_owned.lock().map_err(|_|"Automation state busy".to_string())? {
            return Ok("service was not started by MOBS; left running".to_string());
        }
        if other_managed_server_running(&state) {return Ok("another managed Minecraft server is running; Playit left active".to_string());}
        let target=resolve_exec(&configured_executable(&state)?).await?;
        if !supports_automatic_service(&target){return Err("systemd service not available".into());}
        if !service_active_async(&target).await? {
            release_auto_ownership(&state)?;
            return Ok("Playit service already stopped".into());
        }
        let expected=*state.playit_auto_owner_pid.lock().map_err(|_|"Automation state busy".to_string())?;
        let current=service_main_pid(&target).await.ok().flatten();
        if expected.is_none() || current!=expected {
            release_auto_ownership(&state)?;
            return Ok("Playit service process changed or PID is unavailable; service left running".into());
        }
        let (success,message)=run_control(&target,Action::Stop).await?;
        if !success {return Err(format!("service stop failed: {message}"));}
        release_auto_ownership(&state)?;
        Ok("Playit service stop requested after the last managed server exited".into())
    }.await;
    log_automation(&app,&id,&result.unwrap_or_else(|e|format!("stop skipped: {e}")));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn address_rejects_urls_and_unsafe_data() {
        for bad in ["https://playit.gg", "token@host", "host/path", "host:0", "host:99999", "-bad.test", "a..b", "host:abc", "x\ny", "[::1]:25565"] {
            assert!(validate_address(bad).is_err(),"{bad}");
        }
        assert_eq!(validate_address("example.playit.gg:4567").unwrap(),"example.playit.gg:4567");
        assert_eq!(validate_address(" ").unwrap(),"");
    }
    #[test]
    fn properties_only_read_explicit_values() {
        let text="#server-port=1\nserver-port=25565\nonline-mode=true\nwhite-list=false";
        assert_eq!(setting_port(text),Some(25565));
        assert_eq!(setting_bool(text,"online-mode"),Some(true));
        assert_eq!(setting_bool(text,"white-list"),Some(false));
        assert_eq!(setting_port("server-port=0"),None);
    }
    #[test]
    fn executable_must_be_explicit() {
        assert_eq!(executable_path("playit").unwrap(),"playit");
        assert!(executable_path("../../random").is_err());
    }
    #[test]
    fn automatic_service_accepts_only_linux_systemd_modes(){
        let mut target=ExecTarget{executable:"playit".into(),mode:"cli".into(),service_name:String::new(),cli_version:String::new(),status_command:String::new(),start_command:String::new(),stop_command:String::new(),restart_command:String::new(),log_command:String::new()};
        assert!(!supports_automatic_service(&target));
        target.mode="systemd-user".into();
        assert!(supports_automatic_service(&target));
        target.mode="systemd-system".into();
        assert!(supports_automatic_service(&target));
    }
    #[test]
    fn host_port_default_works() {
        assert_eq!(parse_host_port("example.playit.gg").unwrap(), ("example.playit.gg".into(), 25565));
        assert_eq!(parse_host_port("example.playit.gg:25570").unwrap(), ("example.playit.gg".into(), 25570));
    }
}
