//! rc.8: opt-in, signed desktop package installation. Disabled unless a build
//! explicitly embeds BOTH a trusted minisign public key and a release repository.
//! Never changes Minecraft installations, worlds or server software.
use crate::{update_feed, update_recovery, AppState};
use serde::Serialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;
use url::Url;

#[derive(Clone, Serialize)]
pub struct InstallReadiness {
    pub enabled: bool,
    pub reason: String,
    pub channel: String,
    pub running_servers: usize,
}

#[derive(Clone, Serialize)]
struct InstallProgress {
    stage: &'static str,
    received: u64,
    total: Option<u64>,
    message: String,
}

fn send_progress(app: &AppHandle, stage: &'static str, received: u64, total: Option<u64>, message: &str) {
    let _ = app.emit("mobs:update-install-progress", InstallProgress {
        stage, received, total, message: message.to_string(),
    });
}

/// The compile-time key is a deliberate trust root. Do NOT accept a runtime
/// key, arbitrary URL, or an env override after the binary is built.
pub(crate) fn trusted_public_key() -> Option<&'static str> {
    if !update_feed::UPDATES_ENABLED || update_feed::UPDATE_CHANNEL != "public" { return None; }
    let key = option_env!("MOBS_UPDATE_PUBKEY")?.trim();
    if !key.starts_with("untrusted comment:") || !key.contains("\nRW") { return None; }
    option_env!("MOBS_UPDATE_REPO")?; // Never silently use the provisional discovery repo for installation.
    update_feed::repository()?;
    Some(key)
}

fn platform_ready() -> Result<(), &'static str> {
    if cfg!(debug_assertions) { return Err("Development builds cannot self-update. Use a signed release bundle."); }
    #[cfg(target_os = "linux")]
    {
        // An arbitrary `target/release/mobs` binary cannot safely replace itself.
        let appimage = std::env::var_os("APPIMAGE").ok_or("This is not running from an AppImage.")?;
        let path = PathBuf::from(appimage);
        if !path.is_file() { return Err("AppImage file is missing."); }
        if !path.parent().is_some_and(|parent| parent.exists()) { return Err("AppImage location is unavailable."); }
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    return Err("Signed auto-install is currently supported only on Linux and Windows.");
    Ok(())
}

fn ensure_idle(state: &AppState) -> Result<usize, String> {
    // Entries remain registered through pending shutdown and stop backup.
    let running = state.processes.lock().map_err(|_| "Process state unavailable".to_string())?.len();
    if running != 0 { return Err(format!("Stop all {running} managed Minecraft server(s) before updating.")); }
    if state.restarts.pending(){return Err("A server restart is still pending.".into());}
    Ok(running)
}

#[tauri::command]
pub fn update_install_readiness(app: AppHandle) -> InstallReadiness {
    let channel = update_feed::UPDATE_CHANNEL.to_owned();
    let state = app.state::<AppState>();
    let running = state.processes.lock().map(|p| p.len()).unwrap_or(0);
    let result = if update_feed::UPDATE_CHANNEL == "private" {
        Err("PRIVATE updates are manual only. A public release cannot replace the PRIVATE build.")
    } else if trusted_public_key().is_none() {
        Err("Signed updates are not configured in this build (repository + public key required).")
    } else {
        platform_ready()
    };
    let result = result.and_then(|_| ensure_idle(&state).map(|_| ()).map_err(|_| "Stop managed servers or finish pending shutdown operations first."));
    InstallReadiness {
        enabled: result.is_ok(),
        reason: match result { Ok(()) => "Ready for signed updates; installation requires confirmation.".into(), Err(message) => message.into() },
        channel,
        running_servers: running,
    }
}

/// Create a verified recovery point before installation. Never touches worlds.
fn snapshot_app_data(state: &AppState, target: &str) -> Result<PathBuf, String> {
    update_recovery::snapshot_before_update(state, target)
}

#[tauri::command]
pub async fn install_signed_update(app: AppHandle, tag: String) -> Result<(), String> {
    if trusted_public_key().is_none() {
        return Err("Signed updates are not configured or disabled for this channel.".into());
    }
    platform_ready().map_err(str::to_string)?;
    let state = app.state::<AppState>();
    // Prevent two parallel update operations and block server start/file edits
    // for the complete download-and-install transaction.
    let _install_lock = state.update_install_lock.try_lock()
        .map_err(|_| "Another update is already in progress.".to_string())?;
    let _file_lock = state.backup_lock.try_lock()
        .map_err(|_| "A file or backup operation is in progress. Try again afterward.".to_string())?;
    ensure_idle(&state)?;

    // Only accept the exact release shown by a successful discovery check.
    // The release path is constructed ourselves; the browser never supplies a URL.
    let expected = {
        let last = state.last_update_check.lock().map_err(|_| "Update check state unavailable".to_string())?;
        let report = last.as_ref().ok_or("Check for updates before installing.")?;
        if report.status != "available" || report.skipped || report.release_tag.as_deref() != Some(tag.as_str()) {
            return Err("The requested release does not match the checked update.".into());
        }
        report.latest_version.clone().ok_or("Missing release version")?
    };
    if tag.len() > 95 || !tag.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b)) {
        return Err("Invalid release tag.".into());
    }
    let current = semver::Version::parse(env!("CARGO_PKG_VERSION")).map_err(|e| e.to_string())?;
    let target = semver::Version::parse(tag.strip_prefix('v').unwrap_or(&tag))
        .map_err(|_| "Release tag is not a semantic version".to_string())?;
    if target <= current || target.to_string() != expected {
        return Err("Refusing to install an unexpected or older version.".into());
    }
    let latest = update_feed::check(&state.http, "").await;
    if latest.status != "available" || latest.release_tag.as_deref() != Some(tag.as_str()) {
        return Err("Release changed since the last check. Refresh and try again.".into());
    }
    let (owner, repo) = update_feed::repository().ok_or("Update repository is unconfigured")?;
    let endpoint = format!("https://github.com/{owner}/{repo}/releases/download/{tag}/latest.json");
    let url = Url::parse(&endpoint).map_err(|e| e.to_string())?;
    let updater = app.updater_builder().endpoints(vec![url])
        .map_err(|e| format!("Invalid update endpoint: {e}"))?
        .build().map_err(|e| format!("Updater is not ready: {e}"))?;
    send_progress(&app, "checking", 0, None, "Checking signed update manifest");
    let update = updater.check().await.map_err(|e| format!("Signed manifest check failed: {e}"))?
        .ok_or("No compatible signed update was found for this platform.")?;
    if semver::Version::parse(update.version.trim_start_matches('v')).ok().as_ref() != Some(&target) {
        return Err("Signed manifest version does not match the selected release.".into());
    }
    send_progress(&app, "downloading", 0, None, "Downloading and verifying signed package");
    let mut received = 0_u64;
    let progress_handle = app.clone();
    // Tauri verifies the downloaded bytes against the embedded public key.
    let bytes = update.download(move |chunk, total| {
        received = received.saturating_add(chunk as u64);
        send_progress(&progress_handle, "downloading", received, total, "Downloading signed package");
    }, || {}).await.map_err(|e| format!("Package download/signature verification failed: {e}"))?;
    ensure_idle(&state)?;
    send_progress(&app, "backing_up", 0, None, "Saving MOBS settings and SQLite snapshot");
    let backup_path = snapshot_app_data(&state, &tag)?;
    ensure_idle(&state)?;
    send_progress(&app, "installing", 0, None, "Installing verified application package");
    update.install(bytes).map_err(|e| format!("Package installation failed. Backup remains at {}: {e}", backup_path.display()))?;
    send_progress(&app, "installed", 0, None, "Update installed. Restarting MOBS");
    // app.restart() is a diverging (!) expression. Keep platform-specific
    // branches so Rust has no unreachable-code warning on Linux.
    // Windows updater starts an installer and exits MOBS itself.
    #[cfg(target_os = "linux")]
    { app.restart() }
    #[cfg(not(target_os = "linux"))]
    { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsigned_build_or_private_channel_never_exposes_trust_key() {
        assert!(trusted_public_key().is_none());
    }

}
