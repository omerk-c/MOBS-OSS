use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Server {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub game_version: String,
    pub loader: String,
    pub loader_version: String,
    pub java_path: String,
    pub memory_mb: u32,
    pub launch_kind: String,
    pub launch_target: String,
}

/// A reversible server-folder archive. No archive is created when only the
/// MOBS database entry is removed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchivedServer {
    pub id: String,
    pub name: String,
    pub original_path: String,
    pub archived_path: String,
    pub archived_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateServer {
    pub name: String,
    pub root: String,
    pub game_version: String,
    pub loader: String,
    pub loader_version: String,
    pub java_path: String,
    pub memory_mb: u32,
    pub eula_accepted: bool,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    pub server_directory: String,
    pub download_directory: String,
    pub java_path: String,
    pub memory_mb: u32,
    pub theme: String,
    pub language: String,
    pub notify: bool,
    pub download_behavior: String,
    pub playit_executable: String,
    pub skipped_update_tag: String,
}
impl Default for Settings {
    fn default() -> Self {
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        Self {
            server_directory: home.join("MOBS Servers").to_string_lossy().to_string(),
            download_directory: home.join("Downloads").join("MOBS").to_string_lossy().to_string(),
            java_path: "java".into(), memory_mb: 4096, theme: "dark".into(),
            language: "en".into(), notify: true, download_behavior: "manual".into(),
            playit_executable: "playit".into(), skipped_update_tag: String::new(),
        }
    }
}
#[derive(Debug, Serialize, Deserialize)]
pub struct GameVersion { pub id: String, #[serde(rename="type")] pub kind: String, pub url: String }
#[derive(Debug, Serialize)]
pub struct GameVersions { pub versions: Vec<GameVersion>, pub cached: bool }
#[derive(Debug, Serialize)]
pub struct JavaRuntime { pub path: String, pub major: u32, pub version: String }
#[derive(Debug, Serialize)]
pub struct LoaderVersion { pub version: String, pub stable: bool }
#[derive(Debug, Serialize, Clone)]
pub struct TaskProgress { pub id: String, pub step: String, pub received: u64, pub total: Option<u64>, pub message: String }
