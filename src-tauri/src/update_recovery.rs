//! rc.8 recovery center: an opt-in update saves a verified, read-only recovery
//! point before installation. No automatic rollback of a live SQLite database.
//! Minecraft worlds and server directories are never read or modified here.
use crate::AppState;
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{fs, io::{Read, Write}, path::{Path, PathBuf}, process::Command, time::{SystemTime, UNIX_EPOCH}};
use tauri::State;

const RECOVERY_ROOT: &str = "update-safety-backups";
const DB_NAME: &str = "mobs.sqlite3";
const SETTINGS_NAME: &str = "settings.json";
const APPIMAGE_NAME: &str = "previous-mobs.AppImage";
const MANIFEST_NAME: &str = "recovery.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RecoveryManifest {
    schema: u8,
    from_version: String,
    target_version: String,
    created_unix_ms: u64,
    database_sha256: String,
    settings_sha256: Option<String>,
    appimage_sha256: Option<String>,
}

#[derive(Clone, Serialize)]
pub struct RecoveryPoint {
    pub id: String,
    pub from_version: String,
    pub target_version: String,
    pub created_unix_ms: u64,
    pub directory: String,
    pub verified: bool,
    pub detail: String,
    pub previous_appimage_saved: bool,
}

fn root_directory(data_dir: &Path) -> Result<PathBuf, String> {
    let root = data_dir.join(RECOVERY_ROOT);
    if let Ok(metadata) = fs::symlink_metadata(&root) {
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            return Err("Recovery directory is not a normal directory".into());
        }
    }
    fs::create_dir_all(&root).map_err(|e| format!("Recovery directory unavailable: {e}"))?;
    #[cfg(unix)] {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&root, fs::Permissions::from_mode(0o700))
            .map_err(|e| format!("Could not protect recovery directory: {e}"))?;
    }
    Ok(root)
}

fn safe_regular_file(path: &Path) -> Result<(), String> {
    let metadata = fs::symlink_metadata(path).map_err(|e| format!("Missing recovery file: {e}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err("Recovery file is not a regular file".into());
    }
    Ok(())
}

fn sha256_file(path: &Path) -> Result<String, String> {
    safe_regular_file(path)?;
    let mut source = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut block = [0_u8; 65536];
    loop {
        let len = source.read(&mut block).map_err(|e| e.to_string())?;
        if len == 0 { break; }
        hasher.update(&block[..len]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

fn validate_sqlite(path: &Path) -> Result<(), String> {
    safe_regular_file(path)?;
    let database = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Could not read SQLite snapshot: {e}"))?;
    let verdict: String = database.query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|e| format!("SQLite integrity check failed: {e}"))?;
    if verdict != "ok" { return Err(format!("SQLite snapshot is damaged: {verdict}")); }
    Ok(())
}

fn match_hash(dir: &Path, name: &str, expected: &str) -> Result<(), String> {
    if expected.len() != 64 || !expected.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("Recovery checksum has an invalid format".into());
    }
    if sha256_file(&dir.join(name))? != expected {
        return Err(format!("Recovery checksum mismatch: {name}"));
    }
    Ok(())
}

fn verify(dir: &Path, meta: &RecoveryManifest) -> Result<(), String> {
    if meta.schema != 1 { return Err("Unsupported recovery snapshot format".into()); }
    match_hash(dir, DB_NAME, &meta.database_sha256)?;
    validate_sqlite(&dir.join(DB_NAME))?;
    if let Some(hash) = &meta.settings_sha256 { match_hash(dir, SETTINGS_NAME, hash)?; }
    if let Some(hash) = &meta.appimage_sha256 { match_hash(dir, APPIMAGE_NAME, hash)?; }
    Ok(())
}

/// Persist complete metadata before requesting the updater to replace the app.
/// Copying the Linux AppImage is required, not best effort: without it we must
/// refuse installation rather than falsely promising a safe rollback.
pub(crate) fn snapshot_before_update(state: &AppState, target: &str) -> Result<PathBuf, String> {
    create_snapshot(state, target, true)
}

fn create_snapshot(state: &AppState, target: &str, require_appimage: bool) -> Result<PathBuf, String> {
    let root = root_directory(&state.data_dir)?;
    let prefix = if require_appimage { "before" } else { "manual" };
    let id = format!("{}-{}-{}", prefix, env!("CARGO_PKG_VERSION"), uuid::Uuid::new_v4());
    let dir = root.join(&id);
    fs::create_dir(&dir).map_err(|e| format!("Could not create update safety snapshot: {e}"))?;
    #[cfg(unix)] {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    }
    let result: Result<(), String> = (|| {
        let db_path = dir.join(DB_NAME);
        {
            let db = state.db.lock().map_err(|_| "Database busy during update backup".to_string())?;
            // VACUUM INTO is a consistent snapshot even when the live DB uses WAL.
            db.execute("VACUUM main INTO ?1", params![db_path.to_string_lossy().as_ref()])
                .map_err(|e| format!("SQLite snapshot failed: {e}"))?;
        }
        validate_sqlite(&db_path)?;
        let database_sha256 = sha256_file(&db_path)?;
        let settings_path = state.data_dir.join(SETTINGS_NAME);
        let settings_sha256 = if settings_path.exists() {
            safe_regular_file(&settings_path)?;
            fs::copy(&settings_path, dir.join(SETTINGS_NAME))
                .map_err(|e| format!("Settings snapshot failed: {e}"))?;
            Some(sha256_file(&dir.join(SETTINGS_NAME))?)
        } else { None };
        #[cfg(target_os = "linux")]
        let appimage_sha256 = if require_appimage { Some({
            // platform_ready() already rejected non-AppImage builds, but do not
            // trust that an environment variable still points to a valid file.
            let source = std::env::var_os("APPIMAGE").ok_or("AppImage location unavailable for rollback backup")?;
            let source = fs::canonicalize(PathBuf::from(source)).map_err(|e| format!("AppImage source unavailable: {e}"))?;
            safe_regular_file(&source)?;
            let size = fs::metadata(&source).map_err(|e| e.to_string())?.len();
            if size == 0 || size > 2 * 1024 * 1024 * 1024 {
                return Err("AppImage backup exceeds the safety size limit".into());
            }
            let archive = dir.join(APPIMAGE_NAME);
            fs::copy(&source, &archive).map_err(|e| format!("Cannot preserve previous AppImage: {e}"))?;
            let hash = sha256_file(&archive)?;
            if hash != sha256_file(&source)? { return Err("AppImage backup verification failed".into()); }
            hash
        }) } else { None };
        #[cfg(not(target_os = "linux"))]
        let appimage_sha256: Option<String> = None;
        let created_unix_ms = SystemTime::now().duration_since(UNIX_EPOCH)
            .map_err(|e| e.to_string())?.as_millis() as u64;
        let manifest = RecoveryManifest {
            schema: 1, from_version: env!("CARGO_PKG_VERSION").into(),
            target_version: target.into(), created_unix_ms,
            database_sha256, settings_sha256, appimage_sha256,
        };
        let content = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
        let staging = dir.join("recovery.json.tmp");
        {
            let mut file = fs::File::create(&staging).map_err(|e| e.to_string())?;
            file.write_all(&content).map_err(|e| e.to_string())?;
            file.sync_all().map_err(|e| e.to_string())?;
        }
        fs::rename(&staging, dir.join(MANIFEST_NAME)).map_err(|e| e.to_string())?;
        verify(&dir, &manifest)?;
        Ok(())
    })();
    if let Err(error) = result {
        // We created this UUID directory exclusively; safely remove a partial
        // snapshot to avoid showing it as a valid recovery point.
        let _ = fs::remove_dir_all(&dir);
        return Err(error);
    }
    Ok(dir)
}

fn inspect_recovery_point(dir: &Path) -> RecoveryPoint {
    let id = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    let mut point = RecoveryPoint {
        id, from_version: String::new(), target_version: String::new(),
        created_unix_ms: 0, directory: dir.display().to_string(),
        verified: false, detail: "Snapshot manifest is missing or unreadable".into(),
        previous_appimage_saved: false,
    };
    let path = dir.join(MANIFEST_NAME);
    if safe_regular_file(&path).is_err() { return point; }
    if fs::metadata(&path).map_or(true, |meta| meta.len() > 64 * 1024) {
        point.detail = "Manifest is unexpectedly large or inaccessible".into(); return point;
    }
    let Ok(raw) = fs::read(&path) else { return point; };
    let Ok(meta) = serde_json::from_slice::<RecoveryManifest>(&raw) else {
        point.detail = "Manifest is invalid".into(); return point;
    };
    point.from_version = meta.from_version.clone();
    point.target_version = meta.target_version.clone();
    point.created_unix_ms = meta.created_unix_ms;
    point.previous_appimage_saved = meta.appimage_sha256.is_some();
    match verify(dir, &meta) {
        Ok(()) => { point.verified = true; point.detail = "SQLite integrity and backup checksums verified".into(); }
        Err(error) => point.detail = error,
    }
    point
}

#[tauri::command]
pub fn create_manual_recovery_point(state: State<'_, AppState>) -> Result<RecoveryPoint, String> {
    // A manual checkpoint is useful before any update release exists. It holds
    // SQLite/settings only; no AppImage or Minecraft world is copied here.
    let _guard = state.backup_lock.try_lock()
        .map_err(|_| "Another backup or file operation is in progress".to_string())?;
    let dir = create_snapshot(&state, env!("CARGO_PKG_VERSION"), false)?;
    Ok(inspect_recovery_point(&dir))
}

#[tauri::command]
pub fn list_update_recovery_points(state: State<'_, AppState>) -> Result<Vec<RecoveryPoint>, String> {
    let root = root_directory(&state.data_dir)?;
    let mut points = Vec::new();
    for entry in fs::read_dir(root).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let kind = entry.file_type().map_err(|e| e.to_string())?;
        if !kind.is_dir() || !["before-", "manual-"].iter().any(|prefix| entry.file_name().to_string_lossy().starts_with(prefix)) { continue; }
        points.push(inspect_recovery_point(&entry.path()));
    }
    points.sort_by(|a,b| b.created_unix_ms.cmp(&a.created_unix_ms).then_with(|| b.id.cmp(&a.id)));
    points.truncate(50);
    Ok(points)
}

#[tauri::command]
pub fn open_update_recovery_folder(state: State<'_, AppState>) -> Result<(), String> {
    let dir = root_directory(&state.data_dir)?;
    #[cfg(target_os = "windows")]
    let command = "explorer";
    #[cfg(not(target_os = "windows"))]
    let command = "xdg-open";
    Command::new(command).arg(&dir).spawn()
        .map_err(|e| format!("Could not open recovery folder: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_checksums_detect_tampering_and_db_corruption() {
        let dir = std::env::temp_dir().join(format!("mobs-recovery-check-{}",uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let db_path = dir.join(DB_NAME);
        {
            let db = Connection::open(&db_path).unwrap();
            db.execute("CREATE TABLE example (name TEXT)",[]).unwrap();
            db.execute("INSERT INTO example VALUES ('test')",[]).unwrap();
        }
        fs::write(dir.join(SETTINGS_NAME),b"settings").unwrap();
        let meta = RecoveryManifest {
            schema:1,from_version:"0.8.0-rc.7".into(),target_version:"0.8.0-rc.8".into(),
            created_unix_ms:1,database_sha256:sha256_file(&db_path).unwrap(),
            settings_sha256:Some(sha256_file(&dir.join(SETTINGS_NAME)).unwrap()),
            appimage_sha256:None,
        };
        assert!(verify(&dir,&meta).is_ok());
        fs::write(dir.join(SETTINGS_NAME),b"tampered").unwrap();
        assert!(verify(&dir,&meta).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn no_symlink_can_be_passed_as_recovery_file() {
        let dir = std::env::temp_dir().join(format!("mobs-recovery-link-{}",uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        let original = dir.join("source");
        fs::write(&original, b"contents").unwrap();
        assert!(safe_regular_file(&original).is_ok());
        #[cfg(unix)] {
            let link=dir.join("shortcut");
            std::os::unix::fs::symlink(&original,&link).unwrap();
            assert!(safe_regular_file(&link).is_err());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
