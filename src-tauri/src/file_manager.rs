//! Restricted per-server file browser and UTF-8 editor.
//! No arbitrary absolute paths, parent traversal or symlink traversal are accepted.
use crate::{storage, AppState};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{collections::VecDeque,fs::{self, File, OpenOptions}, io::{Read, Write}, path::{Component, Path, PathBuf}, time::{SystemTime, UNIX_EPOCH}};
use tauri::State;

const MAX_TEXT_BYTES: u64 = 1_048_576; // 1 MiB per editable/readable file
const MAX_ENTRIES: usize = 500;
const MAX_SEARCH_RESULTS: usize = 150;
const MAX_SEARCH_SCANNED: usize = 12000;
const MAX_SEARCH_DEPTH: usize = 8;

#[derive(Serialize)]
pub struct FileEntry {
    pub name: String,
    pub relative_path: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub size_bytes: Option<u64>,
    pub editable: bool,
}
#[derive(Serialize)]
pub struct DirectoryListing { pub relative_path: String, pub entries: Vec<FileEntry>, pub truncated: bool }
#[derive(Serialize)]
pub struct FileSearchResults {
    pub entries: Vec<FileEntry>,
    pub truncated: bool,
    pub scanned_count: usize,
}
#[derive(Serialize)]
pub struct TextDocument {
    pub relative_path: String,
    pub content: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub editable: bool,
}
#[derive(Serialize)]
pub struct SaveResult { pub sha256: String, pub backup_path: String, pub size_bytes: u64 }

fn relative_components(relative: &str, allow_root: bool) -> Result<PathBuf, String> {
    if relative.is_empty() && allow_root { return Ok(PathBuf::new()); }
    if relative.is_empty() || relative.len()>4096 || relative.contains('\\') || relative.contains('\0') || relative.contains(':') {
        return Err("Invalid relative file path".into());
    }
    if relative.split('/').any(|part|part.is_empty() || part=="." || part==".." || part.starts_with(".mobs-")) {
        return Err("Relative paths cannot contain dot segments or private MOBS files".into());
    }
    let mut clean=PathBuf::new();
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(part) if !part.to_string_lossy().starts_with(".mobs-") => clean.push(part),
            _=>return Err("Only ordinary paths inside the server folder are allowed".into()),
        }
    }
    if clean.as_os_str().is_empty() {return Err("Invalid file path".into());}
    Ok(clean)
}
fn server_root(state:&AppState,id:&str)->Result<PathBuf,String>{
    let server=storage::get(&*state.db.lock().map_err(|_|"Database busy".to_string())?,id)?;
    let original=Path::new(&server.folder);
    if fs::symlink_metadata(original).map_err(|e|format!("Server folder unavailable: {e}"))?.file_type().is_symlink() {
        return Err("A symbolic-link server root is not supported by the file editor".into());
    }
    let root=fs::canonicalize(original).map_err(|e|e.to_string())?;
    if !root.is_dir(){return Err("Server directory is not a folder".into());}
    Ok(root)
}
fn safe_path(root:&Path,relative:&str,allow_root:bool)->Result<PathBuf,String>{
    let clean=relative_components(relative,allow_root)?;
    // A caller may supply a normal Windows path, while canonicalize() below
    // returns a verbatim path (\\?\C:\...). Compare like with like.
    let canonical_root=fs::canonicalize(root).map_err(|e|e.to_string())?;
    let mut path=canonical_root.clone();
    for part in clean.components(){
        path.push(part.as_os_str());
        if fs::symlink_metadata(&path).map_err(|e|format!("File not found: {e}"))?.file_type().is_symlink(){
            return Err("Symbolic links are not available in the MOBS file editor".into());
        }
    }
    let canonical=fs::canonicalize(&path).map_err(|e|e.to_string())?;
    if !canonical.starts_with(&canonical_root){return Err("Path is outside the managed server folder".into());}
    Ok(canonical)
}
fn text_allowed(path:&Path)->bool {
    matches!(path.extension().and_then(|s|s.to_str()).unwrap_or("").to_ascii_lowercase().as_str(),
        "properties"|"json"|"json5"|"toml"|"yml"|"yaml"|"cfg"|"conf"|"ini"|"txt"|"md"|"mcfunction"|"log")
}
fn editable(path:&Path)->bool {text_allowed(path) && !path.extension().and_then(|s|s.to_str()).unwrap_or("").eq_ignore_ascii_case("log")}
fn hash(bytes:&[u8])->String {format!("{:x}", Sha256::digest(bytes))}
fn read_limited(path:&Path)->Result<Vec<u8>,String>{
    let meta=fs::metadata(path).map_err(|e|e.to_string())?;
    if !meta.is_file(){return Err("Not a regular file".into());}
    if meta.len()>MAX_TEXT_BYTES {return Err("File exceeds the 1 MiB text editor limit".into());}
    let mut bytes=Vec::new();
    File::open(path).map_err(|e|e.to_string())?.take(MAX_TEXT_BYTES+1)
        .read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.len() as u64>MAX_TEXT_BYTES || bytes.contains(&0){return Err("Binary or oversized file cannot be opened as text".into());}
    std::str::from_utf8(&bytes).map_err(|_|"File is not UTF-8 text".to_string())?;
    Ok(bytes)
}
fn online_mode_allowed(path:&Path,content:&str)->Result<(),String>{
    if path.file_name().and_then(|x|x.to_str())==Some("server.properties") {
        for line in content.lines() {
            let line=line.trim();
            if line.starts_with('#') || line.starts_with('!'){continue;}
            if let Some((key,value))=line.split_once('=') {
                if key.trim()=="online-mode" && value.trim().eq_ignore_ascii_case("false") {
                    return Err("MOBS requires online-mode=true for official Minecraft account verification".into());
                }
            }
        }
    }
    Ok(())
}

#[tauri::command]
pub fn list_server_files(state:State<'_,AppState>,server_id:String,relative_path:String)->Result<DirectoryListing,String>{
    let root=server_root(&state,&server_id)?;
    let dir=safe_path(&root,&relative_path,true)?;
    if !dir.is_dir(){return Err("Not a directory".into());}
    let mut entries=Vec::new();let mut truncated=false;
    for record in fs::read_dir(dir).map_err(|e|e.to_string())? {
        let record=record.map_err(|e|e.to_string())?;
        let filename=record.file_name();
        let Some(name)=filename.to_str() else {continue;};
        let name=name.to_string();
        if name.starts_with(".mobs-"){continue;}
        let meta=fs::symlink_metadata(record.path()).map_err(|e|e.to_string())?;
        let sym=meta.file_type().is_symlink();
        let is_dir=meta.is_dir()&&!sym;
        let relative=if relative_path.is_empty(){name.clone()}else{format!("{relative_path}/{name}")};
        entries.push(FileEntry{name,relative_path:relative,is_dir,is_symlink:sym,size_bytes:if meta.is_file(){Some(meta.len())}else{None},editable:!sym && meta.is_file() && meta.len()<=MAX_TEXT_BYTES && text_allowed(&record.path())});
        if entries.len()>=MAX_ENTRIES {truncated=true;break;}
    }
    entries.sort_by(|a,b|b.is_dir.cmp(&a.is_dir).then_with(||a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    Ok(DirectoryListing{relative_path,entries,truncated})
}

/// Bounded breadth-first filename search, excluding all symlinks and private MOBS files.
/// Traversal never follows any directory entry whose metadata reports a symlink.
fn search_names(root:&Path,query:&str)->Result<FileSearchResults,String>{
    let query=query.trim();
    if query.chars().count()<2 || query.chars().count()>120 || query.contains('\0') {
        return Err("Search needs 2 to 120 characters".into());
    }
    let needle=query.to_lowercase();
    let mut queue=VecDeque::from([(root.to_path_buf(),String::new(),0usize)]);
    let mut entries=Vec::new();
    let mut scanned_count=0usize;
    let mut truncated=false;
    while let Some((dir,prefix,depth))=queue.pop_front(){
        let listing=match fs::read_dir(&dir){Ok(items)=>items,Err(_) if depth>0=>continue,Err(e)=>return Err(e.to_string())};
        for item in listing {
            let item=match item{Ok(item)=>item,Err(_)=>continue};
            scanned_count+=1;
            if scanned_count>MAX_SEARCH_SCANNED {truncated=true;break;}
            let Some(name)=item.file_name().to_str().map(str::to_owned) else {continue};
            if name.starts_with(".mobs-") {continue;}
            let relative=if prefix.is_empty(){name.clone()}else{format!("{prefix}/{name}")};
            if relative_components(&relative,false).is_err(){continue;}
            let path=item.path();
            let meta=match fs::symlink_metadata(&path){Ok(meta)=>meta,Err(_)=>continue};
            // Never traverse / search symlink targets, even those pointing inside root.
            if meta.file_type().is_symlink(){continue;}
            let is_dir=meta.is_dir();
            if name.to_lowercase().contains(&needle){
                entries.push(FileEntry{name,relative_path:relative.clone(),is_dir,is_symlink:false,
                    size_bytes:if meta.is_file(){Some(meta.len())}else{None},
                    editable:meta.is_file() && meta.len()<=MAX_TEXT_BYTES && text_allowed(&path)});
                if entries.len()>=MAX_SEARCH_RESULTS {truncated=true;break;}
            }
            if is_dir {
                if depth<MAX_SEARCH_DEPTH {queue.push_back((path,relative,depth+1));}
                else {truncated=true;}
            }
        }
        if truncated && (entries.len()>=MAX_SEARCH_RESULTS || scanned_count>MAX_SEARCH_SCANNED){break;}
    }
    entries.sort_by(|a,b|b.is_dir.cmp(&a.is_dir).then_with(||a.relative_path.to_lowercase().cmp(&b.relative_path.to_lowercase())));
    Ok(FileSearchResults{entries,truncated,scanned_count})
}

#[tauri::command]
pub fn search_server_files(state:State<'_,AppState>,server_id:String,query:String)->Result<FileSearchResults,String>{
    let root=server_root(&state,&server_id)?;
    search_names(&root,&query)
}

#[tauri::command]
pub fn read_server_file(state:State<'_,AppState>,server_id:String,relative_path:String)->Result<TextDocument,String>{
    let root=server_root(&state,&server_id)?;
    let path=safe_path(&root,&relative_path,false)?;
    if !text_allowed(&path){return Err("Only recognized text file formats can be opened".into());}
    let bytes=read_limited(&path)?;
    let sha256=hash(&bytes);
    let size_bytes=bytes.len() as u64;
    let content=String::from_utf8(bytes).map_err(|e|e.to_string())?;
    Ok(TextDocument{relative_path,content,sha256,size_bytes,editable:editable(&path)})
}

/// Save is refused if the file changed after opening, or if the server is running.
/// Before replacement a copy of the original content is written to MOBS's own local data directory.
#[tauri::command]
pub fn save_server_file(state:State<'_,AppState>,server_id:String,relative_path:String,content:String,expected_sha256:String)->Result<SaveResult,String>{
    if content.len() as u64>MAX_TEXT_BYTES || content.contains('\0'){return Err("Text is binary or exceeds 1 MiB".into());}
    if expected_sha256.len()!=64 || !expected_sha256.bytes().all(|b|b.is_ascii_hexdigit()) {
        return Err("Missing or invalid file revision token".into());
    }
    let _file_guard=state.backup_lock.try_lock().map_err(|_|"Another file operation is in progress".to_string())?;
    let root=server_root(&state,&server_id)?;
    let path=safe_path(&root,&relative_path,false)?;
    if !editable(&path){return Err("This file type is read-only".into());}
    if state.processes.lock().map_err(|_|"Process lock busy".to_string())?.get_mut(&server_id)
        .map(|child|child.try_wait().map(|status|status.is_none()).map_err(|e|e.to_string()))
        .transpose()?.unwrap_or(false) {return Err("Stop the Minecraft server before editing its files".into());}
    online_mode_allowed(&path,&content)?;
    let original=read_limited(&path)?;
    if hash(&original)!=expected_sha256.to_ascii_lowercase(){return Err("The file has changed since it was opened. Reload it before saving".into());}
    if original==content.as_bytes(){return Ok(SaveResult{sha256:hash(&original),backup_path:String::new(),size_bytes:original.len() as u64});}
    let backup_dir=state.data_dir.join("file-edit-backups").join(hash(server_id.as_bytes()));
    fs::create_dir_all(&backup_dir).map_err(|e|format!("Cannot create backup folder: {e}"))?;
    let timestamp=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let backup_path=backup_dir.join(format!("{}-{}-{}.bak",timestamp,uuid::Uuid::new_v4(),hash(relative_path.as_bytes())));
    let mut backup_options=OpenOptions::new();
    backup_options.write(true).create_new(true);
    #[cfg(unix)] {
        use std::os::unix::fs::OpenOptionsExt;
        backup_options.mode(0o600); // restrict access to backed-up server configuration
    }
    let mut backup=backup_options.open(&backup_path).map_err(|e|format!("Backup creation failed: {e}"))?;
    backup.write_all(&original).and_then(|_|backup.sync_all()).map_err(|e|format!("Backup could not be written: {e}"))?;
    let parent=path.parent().ok_or("Invalid file parent")?;
    let filename=path.file_name().ok_or("Invalid file name")?.to_string_lossy();
    let temp=parent.join(format!(".mobs-edit-{}-{}",filename,uuid::Uuid::new_v4()));
    let result=(||->Result<(),String>{
        let mut staged=OpenOptions::new().write(true).create_new(true).open(&temp).map_err(|e|e.to_string())?;
        staged.write_all(content.as_bytes()).map_err(|e|e.to_string())?;
        staged.set_permissions(fs::metadata(&path).map_err(|e|e.to_string())?.permissions()).map_err(|e|e.to_string())?;
        staged.sync_all().map_err(|e|e.to_string())?;
        // Keep the original path in place until the staged file is complete.
        fs::rename(&temp,&path).map_err(|e|format!("Could not replace file (backup remains available): {e}"))
    })();
    if result.is_err(){let _=fs::remove_file(&temp);}
    result?;
    Ok(SaveResult{sha256:hash(content.as_bytes()),backup_path:backup_path.to_string_lossy().to_string(),size_bytes:content.len() as u64})
}


// File mutations are restricted to one managed server, require a stopped server,
// and share the editor/backup operation lock. Never follow symlinks or overwrite files.
const MAX_COPY_ENTRIES: usize = 30_000;
const MAX_COPY_BYTES: u64 = 2 * 1024 * 1024 * 1024;

#[derive(Serialize)]
pub struct FileOperationResult {
    pub relative_path: String,
    pub trash_path: Option<String>,
}

fn require_stopped(state: &AppState, server_id: &str) -> Result<(), String> {
    let mut processes = state.processes.lock().map_err(|_| "Process lock busy".to_string())?;
    if processes.get_mut(server_id)
        .map(|child| child.try_wait().map(|status| status.is_none()).map_err(|e| e.to_string()))
        .transpose()?.unwrap_or(false) {
        return Err("Stop the Minecraft server before changing files".into());
    }
    Ok(())
}

fn safe_name(name: &str) -> Result<(), String> {
    let cleaned = relative_components(name, false)?;
    if cleaned.components().count() != 1 || name == "." || name == ".." {
        return Err("Enter a single file or folder name".into());
    }
    Ok(())
}

fn destination_path(root: &Path, directory: &str, name: &str) -> Result<PathBuf, String> {
    safe_name(name)?;
    let parent = safe_path(root, directory, true)?;
    if !parent.is_dir() { return Err("Paste destination is not a folder".into()); }
    Ok(parent.join(name))
}

fn ensure_unused(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(_) => Err("A file or folder with this name already exists".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("Cannot check destination: {e}")),
    }
}

// A name collision during Copy is resolved by naming a new copy, never overwriting.
fn free_copy_name(root: &Path, directory: &str, original: &str, is_dir: bool) -> Result<(String, PathBuf), String> {
    let mut candidate = original.to_string();
    for i in 0..101 {
        let dest = destination_path(root, directory, &candidate)?;
        match fs::symlink_metadata(&dest) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok((candidate, dest)),
            Err(e) => return Err(format!("Cannot check destination: {e}")),
            Ok(_) => {
                let (stem, extension) = if !is_dir {
                    original.rsplit_once('.').filter(|(stem, _)| !stem.is_empty())
                        .map(|(stem, ext)| (stem, format!(".{ext}")))
                        .unwrap_or((original, String::new()))
                } else { (original, String::new()) };
                candidate = if i == 0 { format!("{stem} - copy{extension}") }
                    else { format!("{stem} - copy {}{extension}", i + 1) };
            }
        }
    }
    Err("Too many files with this name".into())
}

fn check_online_file_target(source: &Path, destination: &Path, root: &Path) -> Result<(), String> {
    // File moves must not bypass the official edition's online-mode protection.
    if destination == root.join("server.properties") && source.is_file() {
        let content = fs::read_to_string(source).map_err(|e| format!("Cannot validate server.properties: {e}"))?;
        online_mode_allowed(destination, &content)?;
    }
    Ok(())
}

struct CopyBudget { entries: usize, bytes: u64 }

fn copy_tree_checked(source: &Path, destination: &Path, budget: &mut CopyBudget) -> Result<(), String> {
    let meta = fs::symlink_metadata(source).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() { return Err("Symbolic links cannot be copied".into()); }
    budget.entries += 1;
    if budget.entries > MAX_COPY_ENTRIES { return Err("Copy exceeds the 30,000-entry safety limit".into()); }
    if meta.is_file() {
        budget.bytes = budget.bytes.checked_add(meta.len()).ok_or("Copy size overflow")?;
        if budget.bytes > MAX_COPY_BYTES { return Err("Copy exceeds the 2 GiB safety limit".into()); }
        let mut input = File::open(source).map_err(|e| e.to_string())?;
        let mut output = OpenOptions::new().write(true).create_new(true).open(destination).map_err(|e| e.to_string())?;
        let written = std::io::copy(&mut input, &mut output).map_err(|e| e.to_string())?;
        if written != meta.len() { return Err("Source file changed during copy".into()); }
        output.sync_all().map_err(|e| e.to_string())?;
        output.set_permissions(meta.permissions()).map_err(|e| e.to_string())?;
    } else if meta.is_dir() {
        fs::create_dir(destination).map_err(|e| e.to_string())?;
        for item in fs::read_dir(source).map_err(|e| e.to_string())? {
            let item = item.map_err(|e| e.to_string())?;
            let name = item.file_name();
            let name = name.to_str().ok_or("Non-UTF-8 file names cannot be copied")?;
            if name.starts_with(".mobs-") { return Err("Private MOBS files cannot be copied".into()); }
            copy_tree_checked(&item.path(), &destination.join(name), budget)?;
        }
    } else { return Err("Only regular files and folders can be copied".into()); }
    Ok(())
}

fn cleanup_staging(path: &Path) {
    // Only our unique .mobs-copy-* staging path is passed here.
    // Inspect links rather than following them, including during cleanup.
    let Ok(meta) = fs::symlink_metadata(path) else { return; };
    if meta.is_dir() {
        if let Ok(children) = fs::read_dir(path) {
            for child in children.flatten() { cleanup_staging(&child.path()); }
        }
        let _ = fs::remove_dir(path);
    } else { let _ = fs::remove_file(path); }
}

#[tauri::command]
pub fn rename_server_entry(state: State<'_, AppState>, server_id: String, relative_path: String, new_name: String) -> Result<FileOperationResult, String> {
    let _guard = state.backup_lock.try_lock().map_err(|_| "Another file operation is in progress".to_string())?;
    require_stopped(&state, &server_id)?;
    let root = server_root(&state, &server_id)?;
    let source = safe_path(&root, &relative_path, false)?;
    safe_name(&new_name)?;
    let old_name = source.file_name().and_then(|x| x.to_str()).ok_or("Invalid file name")?;
    if old_name == new_name.as_str() { return Ok(FileOperationResult { relative_path, trash_path: None }); }
    let parent = source.parent().ok_or("Invalid source")?;
    let destination = parent.join(&new_name);
    ensure_unused(&destination)?;
    check_online_file_target(&source, &destination, &root)?;
    fs::rename(&source, &destination).map_err(|e| format!("Rename failed: {e}"))?;
    let directory = Path::new(&relative_path).parent().and_then(|p| p.to_str()).unwrap_or("");
    let result = if directory.is_empty() { new_name } else { format!("{directory}/{new_name}") };
    Ok(FileOperationResult { relative_path: result, trash_path: None })
}

#[tauri::command]
pub fn copy_server_entry(state: State<'_, AppState>, server_id: String, relative_path: String, destination_dir: String) -> Result<FileOperationResult, String> {
    let _guard = state.backup_lock.try_lock().map_err(|_| "Another file operation is in progress".to_string())?;
    require_stopped(&state, &server_id)?;
    let root = server_root(&state, &server_id)?;
    let source = safe_path(&root, &relative_path, false)?;
    let parent = safe_path(&root, &destination_dir, true)?;
    if !parent.is_dir() { return Err("Paste destination is not a folder".into()); }
    if source.is_dir() && parent.starts_with(&source) { return Err("Cannot copy a folder into itself".into()); }
    let name = source.file_name().and_then(|x| x.to_str()).ok_or("Invalid source name")?;
    let (new_name, destination) = free_copy_name(&root, &destination_dir, name, source.is_dir())?;
    check_online_file_target(&source, &destination, &root)?;
    // Copy to a unique hidden staging path; publish only when fully copied.
    let staging = parent.join(format!(".mobs-copy-{}", uuid::Uuid::new_v4()));
    ensure_unused(&staging)?;
    let mut budget = CopyBudget { entries: 0, bytes: 0 };
    let result = copy_tree_checked(&source, &staging, &mut budget)
        .and_then(|_| { ensure_unused(&destination)?; fs::rename(&staging, &destination).map_err(|e| e.to_string()) });
    if result.is_err() { cleanup_staging(&staging); }
    result.map_err(|e| format!("Copy failed: {e}"))?;
    let relative = if destination_dir.is_empty() { new_name } else { format!("{destination_dir}/{new_name}") };
    Ok(FileOperationResult { relative_path: relative, trash_path: None })
}

#[tauri::command]
pub fn move_server_entry(state: State<'_, AppState>, server_id: String, relative_path: String, destination_dir: String) -> Result<FileOperationResult, String> {
    let _guard = state.backup_lock.try_lock().map_err(|_| "Another file operation is in progress".to_string())?;
    require_stopped(&state, &server_id)?;
    let root = server_root(&state, &server_id)?;
    let source = safe_path(&root, &relative_path, false)?;
    let name = source.file_name().and_then(|x| x.to_str()).ok_or("Invalid source name")?;
    let destination = destination_path(&root, &destination_dir, name)?;
    if source == destination { return Err("This item is already in the destination folder".into()); }
    if source.is_dir() && destination.starts_with(&source) { return Err("Cannot move a folder into itself".into()); }
    ensure_unused(&destination)?;
    check_online_file_target(&source, &destination, &root)?;
    fs::rename(&source, &destination).map_err(|e| format!("Move failed: {e}"))?;
    let relative = if destination_dir.is_empty() { name.to_string() } else { format!("{destination_dir}/{name}") };
    Ok(FileOperationResult { relative_path: relative, trash_path: None })
}

// Trash should be a move, never an irreversible delete. A central MOBS trash
// may live on another filesystem (e.g. external disk, a separate /home mount).
// In that case keep the removed entry on its original filesystem, inside the
// protected .mobs-trash directory at the managed server root.
fn checked_trash_directory(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| format!("Cannot create MOBS trash directory: {e}"))?;
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("MOBS trash must be a real directory, not a symbolic link".into());
    }
    Ok(())
}

fn trash_destination(directory: &Path, name: &str) -> Result<PathBuf, String> {
    let destination = directory.join(format!("{}-{name}", uuid::Uuid::new_v4()));
    ensure_unused(&destination)?;
    Ok(destination)
}

fn move_to_mobs_trash(source: &Path, name: &str, central_dir: &Path, server_root: &Path) -> Result<PathBuf, String> {
    // Validate the central directory itself, not only the final per-server folder.
    let primary = central_dir.parent()
        .ok_or_else(|| "Invalid central trash location".to_string())
        .and_then(checked_trash_directory)
        .and_then(|_| checked_trash_directory(central_dir))
        .and_then(|_| trash_destination(central_dir, name))
        .and_then(|destination| {
            fs::rename(source, &destination)
                .map_err(|e| format!("Cannot move into central trash: {e}"))?;
            Ok(destination)
        });
    match primary {
        Ok(destination) => Ok(destination),
        Err(primary_error) => {
            // A rename inside the same server filesystem is atomic and does not
            // consume another whole copy of a Minecraft world. This path is
            // hidden from the file browser by its .mobs- prefix.
            let local_dir = server_root.join(".mobs-trash");
            let local = checked_trash_directory(&local_dir)
                .and_then(|_| trash_destination(&local_dir, name))
                .and_then(|destination| {
                    fs::rename(source, &destination)
                        .map_err(|e| format!("Cannot move into same-disk trash: {e}"))?;
                    Ok(destination)
                });
            local.map_err(|local_error| format!(
                "Cannot move to MOBS trash (central: {primary_error}; local: {local_error}). Original item has not been deleted."
            ))
        }
    }
}

#[tauri::command]
pub fn trash_server_entry(state: State<'_, AppState>, server_id: String, relative_path: String) -> Result<FileOperationResult, String> {
    let _guard = state.backup_lock.try_lock().map_err(|_| "Another file operation is in progress".to_string())?;
    require_stopped(&state, &server_id)?;
    let root = server_root(&state, &server_id)?;
    let source = safe_path(&root, &relative_path, false)?;
    let name = source.file_name().and_then(|x| x.to_str()).ok_or("Invalid file name")?;
    let server_trash = state.data_dir.join("file-trash").join(hash(server_id.as_bytes()));
    let destination = move_to_mobs_trash(&source, name, &server_trash, &root)?;
    Ok(FileOperationResult { relative_path, trash_path: Some(destination.to_string_lossy().to_string()) })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn refuses_absolute_and_traversal(){
        for p in ["../x","a/../x","/etc/passwd","./x","a\\b","C:/Windows",".mobs-edit-test"] {assert!(relative_components(p,false).is_err(),"{p}");}
        assert!(relative_components("config/server.toml",false).is_ok());
        assert!(relative_components("",true).is_ok());
    }
    #[test]
    fn refuses_symlink_escape(){
        let base=std::env::temp_dir().join(format!("mobs-file-tests-{}",uuid::Uuid::new_v4()));
        fs::create_dir_all(&base).unwrap();
        #[cfg(unix)] {std::os::unix::fs::symlink("/etc",base.join("other")).unwrap();assert!(safe_path(&base,"other/passwd",false).is_err());}
        fs::write(base.join("safe.txt"),"hello").unwrap();
        assert!(safe_path(&base,"safe.txt",false).is_ok());
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn name_search_is_recursive_bounded_and_symlink_safe(){
        let base=std::env::temp_dir().join(format!("mobs-name-search-{}",uuid::Uuid::new_v4()));
        fs::create_dir_all(base.join("config/sub")).unwrap();
        fs::write(base.join("config/sub/server.properties"),"test=true").unwrap();
        fs::write(base.join("server.properties"),"test=true").unwrap();
        fs::write(base.join(".mobs-secret.txt"),"secret").unwrap();
        #[cfg(unix)] std::os::unix::fs::symlink("/etc",base.join("hidden-elsewhere")).unwrap();
        let results=search_names(&base,"properties").unwrap();
        assert_eq!(results.entries.len(),2);
        assert!(results.entries.iter().any(|e|e.relative_path=="config/sub/server.properties"));
        assert!(search_names(&base,"x").is_err());
        assert!(!search_names(&base,"secret").unwrap().entries.iter().any(|e|e.name.starts_with(".mobs-")));
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn trash_moves_into_central_directory_when_available() {
        let root = std::env::temp_dir().join(format!("mobs-trash-main-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let source = root.join("config.txt");
        fs::write(&source, b"important config").unwrap();
        let target = move_to_mobs_trash(&source, "config.txt", &root.join("trash/abc"), &root).unwrap();
        assert!(target.starts_with(root.join("trash/abc")));
        assert_eq!(fs::read(target).unwrap(), b"important config");
        assert!(!source.exists());
        assert!(!root.join(".mobs-trash").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn trash_uses_same_disk_fallback_if_central_destination_is_unavailable() {
        let root = std::env::temp_dir().join(format!("mobs-trash-local-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("world/region")).unwrap();
        fs::write(root.join("world/region/r.0.0.mca"), b"keep the world").unwrap();
        // Deliberately make central trash unusable without relying on mount setup.
        fs::write(root.join("not-a-folder"), b"file").unwrap();
        let destination = move_to_mobs_trash(&root.join("world"), "world", &root.join("not-a-folder/trash"), &root).unwrap();
        assert!(destination.starts_with(root.join(".mobs-trash")));
        assert_eq!(fs::read(destination.join("region/r.0.0.mca")).unwrap(), b"keep the world");
        assert!(!root.join("world").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn trash_refuses_symlink_fallback_and_preserves_source() {
        #[cfg(unix)] {
            let root = std::env::temp_dir().join(format!("mobs-trash-link-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&root).unwrap();
            fs::write(root.join("keep.txt"), b"keep me").unwrap();
            fs::write(root.join("blocked"), b"file").unwrap();
            std::os::unix::fs::symlink(std::env::temp_dir(), root.join(".mobs-trash")).unwrap();
            let result = move_to_mobs_trash(&root.join("keep.txt"), "keep.txt", &root.join("blocked/trash"), &root);
            assert!(result.is_err());
            assert_eq!(fs::read(root.join("keep.txt")).unwrap(), b"keep me");
            fs::remove_file(root.join(".mobs-trash")).unwrap();
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn trash_fallback_handles_actual_cross_device_rename_when_available() {
        use std::os::unix::fs::MetadataExt;
        let ram = Path::new("/dev/shm");
        let temp = std::env::temp_dir();
        let (Ok(ram_meta), Ok(temp_meta)) = (fs::metadata(ram), fs::metadata(&temp)) else { return; };
        if ram_meta.dev() == temp_meta.dev() { return; }
        let root = ram.join(format!("mobs-trash-cross-device-{}", uuid::Uuid::new_v4()));
        if fs::create_dir(&root).is_err() { return; }
        let source = root.join("server.properties");
        fs::write(&source, b"motd=test").unwrap();
        let central = temp.join(format!("mobs-cross-device-test-{}", uuid::Uuid::new_v4())).join("server");
        let result = move_to_mobs_trash(&source, "server.properties", &central, &root).unwrap();
        assert!(result.starts_with(root.join(".mobs-trash")));
        assert_eq!(fs::read(&result).unwrap(), b"motd=test");
        assert!(!source.exists());
        fs::remove_dir_all(root).unwrap();
        fs::remove_dir_all(central.parent().unwrap()).unwrap();
    }

    #[test]
    fn file_ops_validate_names_and_safe_copy() {
        let root = std::env::temp_dir().join(format!("mobs-file-ops-{}",uuid::Uuid::new_v4()));
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("test.txt"), b"original").unwrap();
        for invalid in ["../escape", "/tmp/test", "a/b", "C:drive", ".mobs-hidden", "a\\b"] {
            assert!(safe_name(invalid).is_err(), "{invalid}");
        }
        assert!(safe_name("revised.txt").is_ok());
        let (copy_name, candidate) = free_copy_name(&root, "", "test.txt", false).unwrap();
        assert_eq!(copy_name, "test - copy.txt");
        assert!(!candidate.exists());
        let mut budget = CopyBudget { entries: 0, bytes: 0 };
        copy_tree_checked(&root.join("test.txt"), &candidate, &mut budget).unwrap();
        assert_eq!(fs::read(&candidate).unwrap(), b"original");
        assert_eq!(budget.entries, 1);
        assert!(destination_path(&root, "../outside", "bad.txt").is_err());
        assert!(ensure_unused(&candidate).is_err());
        fs::create_dir_all(root.join("tree")).unwrap();
        fs::write(root.join("tree/nested.txt"), "hello").unwrap();
        #[cfg(unix)] std::os::unix::fs::symlink("/etc/passwd", root.join("tree/link")).unwrap();
        let mut budget = CopyBudget { entries: 0, bytes: 0 };
        let staged = root.join(".mobs-copy-test");
        #[cfg(unix)] assert!(copy_tree_checked(&root.join("tree"), &staged, &mut budget).is_err());
        #[cfg(not(unix))] copy_tree_checked(&root.join("tree"), &staged, &mut budget).unwrap();
        cleanup_staging(&staged);
        assert!(!staged.exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn file_op_protects_official_server_properties() {
        let root = std::env::temp_dir().join(format!("mobs-property-move-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("offline.txt"), "online-mode=false\n").unwrap();
        // Official release blocks copying an offline properties file onto the root properties path.
        let check = check_online_file_target(&root.join("offline.txt"), &root.join("server.properties"), &root);
        if online_mode_allowed(Path::new("server.properties"), "online-mode=false\n").is_err() {
            assert!(check.is_err());
        } else { assert!(check.is_ok()); } // Alternate builds use separate policies.
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn blocks_binary_and_offline_mode(){
        assert!(online_mode_allowed(Path::new("server.properties"),"online-mode=false\n").is_err());
        assert!(online_mode_allowed(Path::new("server.properties"),"online-mode=true\n").is_ok());
        assert!(editable(Path::new("server.properties")));
        assert!(!editable(Path::new("latest.log")));
        assert!(!text_allowed(Path::new("world/level.dat")));
    }
}
