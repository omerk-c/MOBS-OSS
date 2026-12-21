//! Explicit per-server opt-in for starting when MOBS launches.
//! To launch on account sign-in, enable MOBS itself in OS autostart.
use crate::{runtime,storage,AppState};
use serde::Serialize;
use tauri::{AppHandle,Manager,State};

#[derive(Clone,Serialize)]
pub struct ServerAutostartPolicy {
    pub server_id:String,
    pub auto_start:bool,
}
#[tauri::command]
pub fn get_server_autostart(state:State<'_,AppState>,server_id:String)->Result<ServerAutostartPolicy,String>{
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    let enabled=storage::server_autostart(&db,&server_id)?;
    Ok(ServerAutostartPolicy{server_id,auto_start:enabled})
}
#[tauri::command]
pub fn set_server_autostart(state:State<'_,AppState>,server_id:String,auto_start:bool)->Result<ServerAutostartPolicy,String>{
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    storage::set_server_autostart(&db,&server_id,auto_start)?;
    Ok(ServerAutostartPolicy{server_id,auto_start})
}
/// Only runs on application startup (never on UI refresh). Use the normal
/// Java/EULA/backup/process-lock preflight; do not bypass any safety checks.
pub fn start_enabled_on_mobs_launch(app:AppHandle){
    tauri::async_runtime::spawn(async move {
        let ids={
            let state=app.state::<AppState>();
            let result=state.db.lock()
                .map_err(|_|"Database busy".to_string())
                .and_then(|db|storage::autostart_servers(&db));
            match result {
                Ok(ids)=>ids,
                Err(error)=>{eprintln!("MOBS startup: could not read server preferences: {error}");return;}
            }
        };
        for id in ids {
            // Existing launch path rejects already running processes and
            // pending backup/stop requests. No automatic retry loops.
            if let Err(error)=runtime::start_server(app.clone(),id.clone()).await {
                runtime::publish_console(&app,&id,"system",&format!("Auto-start failed: {error}"));
                eprintln!("MOBS auto-start failed for {id}: {error}");
            } else {
                runtime::publish_console(&app,&id,"system","Auto-start completed after MOBS launch");
            }
        }
    });
}
