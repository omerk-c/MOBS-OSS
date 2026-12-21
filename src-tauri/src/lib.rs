mod model;
mod storage;
mod versions;
mod java;
mod install;
mod server_software;
mod runtime;
mod lifecycle;
mod restart;
mod metrics;
mod file_manager;
mod players;
mod properties;
mod mods;
mod plugins;
mod modpacks;
mod modpack_online;
mod import_server;
mod backups;
mod playit;
mod minecraft_ping;
mod velocity;
mod server_autostart;
mod launch_preferences;
mod update_feed;
mod update_install;
mod update_recovery;

use reqwest::Client;
use rusqlite::Connection;
use std::{collections::{HashMap,VecDeque},path::PathBuf,sync::{atomic::AtomicU64,Mutex}};
use tauri::{Manager, State};
use model::{Settings,GameVersions,JavaRuntime,LoaderVersion};

pub struct AppState {
    data_dir:PathBuf,
    db:Mutex<Connection>,
    processes:lifecycle::Registry,
    restarts:restart::RestartBook,
    metrics:Mutex<metrics::MetricsSampler>,
    player_tracking:Mutex<HashMap<String,players::PlayerTracker>>,
    exit_reports:Mutex<HashMap<String,runtime::ServerExitReport>>,
    http:Client,
    last_update_check:Mutex<Option<update_feed::UpdateCheck>>,
    update_install_lock:tokio::sync::Mutex<()>,
    backup_lock:tokio::sync::Mutex<()>,
    playit_control:tokio::sync::Mutex<()>,
    /// Tracks ONLY service instances automatically started in this MOBS session.
    playit_auto_owned:Mutex<bool>,
    playit_auto_owner_pid:Mutex<Option<u32>>,
    playit_auto_events:Mutex<HashMap<String,String>>,
    console_history:Mutex<HashMap<String,VecDeque<runtime::ConsoleLine>>>,
    console_sequence:AtomicU64,
}

#[tauri::command]
fn get_settings(state:State<'_,AppState>)->Result<Settings,String>{storage::read_settings(&state.data_dir)}
#[tauri::command]
fn update_settings(state:State<'_,AppState>,settings:Settings)->Result<(),String>{storage::save_settings(&state.data_dir,&settings)}
#[tauri::command]
async fn minecraft_versions(state:State<'_,AppState>)->Result<GameVersions,String>{versions::game_versions(&state.http,&state.data_dir).await}
#[tauri::command]
async fn available_loaders(state:State<'_,AppState>,loader:String,game_version:String)->Result<Vec<LoaderVersion>,String>{
    versions::loader_versions(&state.http,&state.data_dir,&loader,&game_version).await
}
#[tauri::command]
async fn velocity_versions(state:State<'_,AppState>)->Result<Vec<String>,String>{
    server_software::velocity_versions(&state.http).await
}
#[tauri::command]
fn detect_java()->Vec<JavaRuntime>{java::discover()}
#[tauri::command]
fn check_java(path:String)->Result<JavaRuntime,String>{java::probe(&path)}

#[tauri::command]
async fn check_for_updates(state:State<'_,AppState>)->Result<update_feed::UpdateCheck,String>{
    let skipped=storage::read_settings(&state.data_dir).map(|s|s.skipped_update_tag).unwrap_or_default();
    let report=update_feed::check(&state.http,&skipped).await;
    if let Ok(mut last)=state.last_update_check.lock(){*last=Some(report.clone());}
    Ok(report)
}
#[tauri::command]
fn get_last_update_check(state:State<'_,AppState>)->Option<update_feed::UpdateCheck>{
    state.last_update_check.lock().ok().and_then(|report|report.clone())
}
#[tauri::command]
fn skip_update_version(state:State<'_,AppState>,tag:String)->Result<(),String>{
    // Only the current, verified release tag can be ignored.
    let mut last=state.last_update_check.lock().map_err(|e|e.to_string())?;
    let Some(report)=last.as_mut() else{return Err("No update has been checked".into())};
    if report.status!="available" || report.release_tag.as_deref()!=Some(tag.as_str()) {
        return Err("Update tag does not match the latest verified release".into());
    }
    let mut settings=storage::read_settings(&state.data_dir)?;
    settings.skipped_update_tag=tag;
    storage::save_settings(&state.data_dir,&settings)?;
    report.skipped=true;
    Ok(())
}
#[tauri::command]
fn finish_splash(app:tauri::AppHandle)->Result<(),String>{
    let main=app.get_webview_window("main").ok_or("Main window not found")?;
    main.show().map_err(|e|e.to_string())?;
    let _=main.set_focus();
    if let Some(splash)=app.get_webview_window("splashscreen"){let _=splash.close();}
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run(){
    let data_dir=dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("MOBS");
    let db=storage::init_db(&data_dir.join("mobs.sqlite3")).expect("Could not open local MOBS database");
    let http=versions::client().expect("Could not initialize HTTP client");
    tauri::Builder::default()
      .plugin(tauri_plugin_opener::init())
      .plugin(tauri_plugin_dialog::init())
      .manage(AppState{data_dir,db:Mutex::new(db),processes:Mutex::new(HashMap::new()),restarts:restart::RestartBook::default(),metrics:Mutex::new(metrics::MetricsSampler::new()),player_tracking:Mutex::new(HashMap::new()),exit_reports:Mutex::new(HashMap::new()),http,last_update_check:Mutex::new(None),update_install_lock:tokio::sync::Mutex::new(()),backup_lock:tokio::sync::Mutex::new(()),playit_control:tokio::sync::Mutex::new(()),playit_auto_owned:Mutex::new(false),playit_auto_owner_pid:Mutex::new(None),playit_auto_events:Mutex::new(HashMap::new()),console_history:Mutex::new(HashMap::new()),console_sequence:AtomicU64::new(0)})
      .setup(|app|{
          // No updater plugin in unsigned or PRIVATE builds.
          if let Some(public_key)=update_install::trusted_public_key(){
              app.handle().plugin(tauri_plugin_updater::Builder::new().pubkey(public_key).build())?;
          }
          backups::start_scheduler(app.handle().clone());
          server_autostart::start_enabled_on_mobs_launch(app.handle().clone());
          // Failsafe if the splash page fails to load. Never make MOBS depend on GitHub.
          let handle=app.handle().clone();
          tauri::async_runtime::spawn(async move {
              tokio::time::sleep(std::time::Duration::from_secs(9)).await;
              if handle.get_webview_window("splashscreen").is_some(){
                  if let Some(main)=handle.get_webview_window("main"){let _=main.show();let _=main.set_focus();}
                  if let Some(splash)=handle.get_webview_window("splashscreen"){let _=splash.close();}
              }
          });
          Ok(())
      })
      .invoke_handler(tauri::generate_handler![
        get_settings,update_settings,check_for_updates,get_last_update_check,skip_update_version,finish_splash,update_install::update_install_readiness,update_install::install_signed_update,update_recovery::list_update_recovery_points,update_recovery::create_manual_recovery_point,update_recovery::open_update_recovery_folder,minecraft_versions,available_loaders,velocity_versions,detect_java,check_java,
        install::create_server,runtime::list_servers,runtime::server_status,runtime::start_server,
        runtime::stop_server,runtime::send_command,runtime::begin_server_restart,runtime::complete_server_restart,runtime::cancel_server_restart,server_autostart::get_server_autostart,server_autostart::set_server_autostart,launch_preferences::get_server_launch_arguments,launch_preferences::set_server_launch_arguments,runtime::server_java_compatibility,runtime::update_server_java_path,runtime::get_server_exit_reports,runtime::clear_server_exit_report,metrics::server_metrics,players::get_player_overview,players::request_player_list,players::manage_player,file_manager::list_server_files,file_manager::search_server_files,file_manager::read_server_file,file_manager::save_server_file,file_manager::rename_server_entry,file_manager::copy_server_entry,file_manager::move_server_entry,file_manager::trash_server_entry,runtime::get_console_history,runtime::clear_console_history,runtime::open_server_folder,runtime::delete_server,
        runtime::list_archived_servers,runtime::restore_archived_server,
        import_server::inspect_existing_server,import_server::import_existing_server,
        backups::create_backup,backups::list_backups,backups::set_backup_policy,backups::get_backup_policy,backups::get_backup_status,backups::delete_backup,backups::restore_backup,
        backups::get_mirror_policy,backups::set_mirror_policy,backups::export_backup,backups::inspect_external_backup,backups::restore_external_backup,
        playit::playit_server_link,playit::playit_save_address,playit::playit_auto_policy,playit::playit_set_auto_policy,playit::playit_auto_report,playit::playit_agent_status,playit::playit_agent_control,playit::playit_agent_logs,playit::playit_public_status,
        properties::read_properties,properties::write_properties,
        velocity::get_velocity_config,velocity::save_velocity_backends,
        mods::search_mods,mods::list_mod_versions,mods::resolve_mod_install,mods::install_mod,mods::list_installed_mods,mods::remove_mod,
        plugins::search_plugins,plugins::list_plugin_versions,plugins::resolve_plugin_install,plugins::install_plugin,plugins::list_installed_plugins,plugins::manage_plugin,plugins::check_plugin_updates,
        modpacks::inspect_modpack,modpacks::import_modpack,modpacks::inspect_remote_modpack,modpacks::import_remote_modpack,
        modpack_online::search_modrinth_packs,modpack_online::list_modrinth_pack_versions,
      ])
      .run(tauri::generate_context!())
      .expect("MOBS desktop runtime failed");
}
