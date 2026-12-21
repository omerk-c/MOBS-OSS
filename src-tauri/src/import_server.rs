use crate::{model::Server, storage, AppState};
use serde::{Deserialize, Serialize};
use std::{fs, path::{Component, Path, PathBuf}};
use tauri::State;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LaunchCandidate { pub kind: String, pub target: String, pub loader_hint: String }
#[derive(Debug, Serialize)]
pub struct ImportPreview {
    pub folder: String,
    pub has_properties: bool,
    pub eula_accepted: bool,
    pub candidates: Vec<LaunchCandidate>,
}
#[derive(Debug, Deserialize)]
pub struct ImportServerInput {
    pub folder: String, pub name: String,
    pub game_version: String, pub loader: String, pub loader_version: String,
    pub java_path: String, pub memory_mb: u32,
    pub launch_kind: String, pub launch_target: String,
}

fn valid_version(s: &str) -> bool {
    !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || ".+_-".contains(c))
}
fn safe_relative(target: &str) -> bool {
    let path = Path::new(target);
    !target.is_empty() && !path.is_absolute() && path.components().all(|c| matches!(c, Component::Normal(_)))
}
fn root(folder: &str) -> Result<PathBuf, String> {
    let path = Path::new(folder);
    if path.is_symlink() || !path.is_dir() { return Err("Choose a real server directory, not a symbolic link".into()); }
    let canonical = fs::canonicalize(path).map_err(|e| e.to_string())?;
    if canonical.parent().is_none() || dirs::home_dir().and_then(|p| fs::canonicalize(p).ok()).as_ref()==Some(&canonical) {
        return Err("Cannot use a filesystem root or home directory as a server".into());
    }
    Ok(canonical)
}
fn scan(folder: &Path) -> Result<Vec<LaunchCandidate>, String> {
    let mut found=Vec::new();
    for item in fs::read_dir(folder).map_err(|e| e.to_string())? {
        let item=item.map_err(|e| e.to_string())?;
        if !item.file_type().map_err(|e| e.to_string())?.is_file(){continue;}
        let filename=item.file_name().to_string_lossy().to_string();
        let lower=filename.to_ascii_lowercase();
        let hint=if lower=="fabric-server-launch.jar" || lower.starts_with("fabric-server-") {"fabric"}
            else if lower.starts_with("forge-") && lower.ends_with(".jar") && !lower.contains("installer") {"forge"}
            else {continue};
        found.push(LaunchCandidate{kind:"jar".into(),target:filename,loader_hint:hint.into()});
    }
    // Forge's installed Java argfiles live under libraries; never follow symlinks.
    let mut stack=vec![(folder.join("libraries"),0usize)];
    let expected=if cfg!(windows){"win_args.txt"}else{"unix_args.txt"};
    let mut inspected=0usize;
    while let Some((dir,depth))=stack.pop(){
        if depth>9 || !dir.is_dir() || dir.is_symlink(){continue;}
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry=entry.map_err(|e|e.to_string())?;
            inspected+=1;
            if inspected>6000 {return Err("Server libraries tree is too large to inspect safely".into());}
            let ty=entry.file_type().map_err(|e|e.to_string())?;
            if ty.is_symlink(){continue;}
            if ty.is_dir(){stack.push((entry.path(),depth+1));}
            else if ty.is_file() && entry.file_name().to_string_lossy()==expected {
                let rel=entry.path().strip_prefix(folder).map_err(|e|e.to_string())?.to_string_lossy().replace('\\',"/");
                found.push(LaunchCandidate{kind:"args".into(),target:rel,loader_hint:"forge".into()});
            }
        }
    }
    found.sort_by(|a,b|a.target.cmp(&b.target));
    Ok(found)
}
pub fn inspect_folder(folder:&str)->Result<ImportPreview,String>{
    let path=root(folder)?;
    let candidates=scan(&path)?;
    if candidates.is_empty(){return Err("No supported Fabric or Forge server launch file found".into());}
    let eula=fs::read_to_string(path.join("eula.txt")).unwrap_or_default();
    Ok(ImportPreview{folder:path.to_string_lossy().to_string(),has_properties:path.join("server.properties").is_file(),
        eula_accepted:eula.lines().any(|line|line.trim()=="eula=true"),candidates})
}
#[tauri::command]
pub fn inspect_existing_server(folder:String)->Result<ImportPreview,String>{inspect_folder(&folder)}
#[tauri::command]
pub fn import_existing_server(state:State<'_,AppState>,input:ImportServerInput)->Result<Server,String>{
    if input.name.trim().len()<2 || input.name.len()>64 || input.name.chars().any(|c| c=='\r'||c=='\n') {
        return Err("Server name must have 2–64 characters".into());
    }
    if !valid_version(&input.game_version) || !valid_version(&input.loader_version) || !["fabric","forge"].contains(&input.loader.as_str()) {
        return Err("Choose a valid Minecraft version and loader".into());
    }
    if !(512..=65536).contains(&input.memory_mb) || input.java_path.trim().is_empty(){return Err("Invalid RAM or Java executable".into());}
    if !safe_relative(&input.launch_target){return Err("Unsafe launcher path".into());}
    let _file_guard=state.backup_lock.try_lock().map_err(|_|"File operations busy".to_string())?;
    // Reinspect on commit: no trust in stale UI previews or arbitrary launch paths.
    let preview=inspect_folder(&input.folder)?;
    if !preview.candidates.iter().any(|x|x.kind==input.launch_kind && x.target==input.launch_target && x.loader_hint==input.loader) {
        return Err("Launcher is no longer available or does not match the selected loader".into());
    }
    let folder=PathBuf::from(&preview.folder);
    let launcher=folder.join(&input.launch_target);
    if launcher.is_symlink() || !launcher.is_file() || !fs::canonicalize(&launcher).map_err(|e|e.to_string())?.starts_with(&folder) {
        return Err("Launcher must be a real file within the server directory".into());
    }
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    for server in storage::all(&db)? {
        if let Ok(other)=fs::canonicalize(&server.folder) {
            if folder.starts_with(&other) || other.starts_with(&folder){return Err("The directory overlaps an existing managed server".into());}
        }
    }
    let server=Server{id:Uuid::new_v4().to_string(),name:input.name.trim().to_string(),folder:preview.folder,
        game_version:input.game_version,loader:input.loader,loader_version:input.loader_version,
        java_path:input.java_path,memory_mb:input.memory_mb,launch_kind:input.launch_kind,launch_target:input.launch_target};
    storage::insert(&db,&server)?;
    Ok(server)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn launcher_paths_are_relative(){for s in ["../java.jar","/tmp/a.jar","a/../../x",".",""]{assert!(!safe_relative(s));}assert!(safe_relative("libraries/net/minecraftforge/unix_args.txt"));}
    #[test]
    fn fabric_import_preview_does_not_modify_files(){
        let dir=std::env::temp_dir().join(format!("mobs-import-test-{}",Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("fabric-server-launch.jar"), b"original").unwrap();
        let result=inspect_folder(dir.to_str().unwrap()).unwrap();
        assert_eq!(result.candidates[0].loader_hint,"fabric");
        assert_eq!(fs::read(dir.join("fabric-server-launch.jar")).unwrap(),b"original");
        fs::remove_dir_all(dir).unwrap();
    }
}
