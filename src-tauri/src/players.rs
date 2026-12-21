//! Player management for MOBS-managed Minecraft Java server processes.
//! Changes go through the server console, never by writing live whitelist/OP JSON.
use crate::{storage, AppState};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::{fs, io::Write, path::Path, sync::OnceLock, time::{SystemTime, UNIX_EPOCH}};
use tauri::{AppHandle, Manager, State};

const MAX_PLAYER_JSON_BYTES: u64 = 512 * 1024;
const PLAYER_LIST_TIMEOUT_MS: u64 = 30_000;
const REQUEST_COOLDOWN_MS: u64 = 3_000;

#[derive(Clone, Serialize, Deserialize)]
pub struct PlayerRecord {
    name: String,
    #[serde(default)]
    uuid: String,
}
#[derive(Clone, Serialize)]
pub struct PlayerListSnapshot {
    pub online_players: Vec<String>,
    pub online_count: u32,
    pub max_players: u32,
    pub updated_at_ms: u64,
}
#[derive(Default)]
pub struct PlayerTracker {
    // Track which process owns the response; never reuse a previous server's list.
    pub session: Option<crate::lifecycle::Session>,
    pub request_at_ms: Option<u64>,
    pub snapshot: Option<PlayerListSnapshot>,
}
#[derive(Serialize)]
pub struct PlayerOverview {
    pub server_id: String,
    pub running: bool,
    pub online: Option<PlayerListSnapshot>,
    pub whitelist_enabled: Option<bool>,
    pub whitelisted: Vec<PlayerRecord>,
    pub operators: Vec<PlayerRecord>,
}

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

fn valid_username(name: &str) -> bool {
    (3..=16).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

// Vanilla server list output: "There are 2 of a max of 20 players online: Alex, Steve".
// If a modded server uses a different/localized format, the UI reports unknown,
// not an invented count. Only parse text after a MOBS-issued `list` request.
fn parse_list_response(line: &str, timestamp: u64) -> Option<PlayerListSnapshot> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(
        r"(?i)\bThere are (\d+) (?:of a max of|out of (?:the )?maximum) (\d+) players online\s*:\s*(.*)$"
    ).expect("valid Minecraft list parser"));
    let captures = re.captures(line)?;
    let count = captures.get(1)?.as_str().parse::<u32>().ok()?;
    let max = captures.get(2)?.as_str().parse::<u32>().ok()?;
    if max > 100_000 || count > max { return None; }
    let raw = captures.get(3)?.as_str().trim();
    let names = if raw.is_empty() { Vec::new() } else {
        raw.split(',').map(str::trim).map(str::to_owned).collect::<Vec<_>>()
    };
    // Reject malformed/partial lines; allow zero players, but don't trust
    // unexpected usernames or a list whose count does not match its names.
    if names.len() != count as usize || names.iter().any(|name| !valid_username(name)) {
        return None;
    }
    Some(PlayerListSnapshot {
        online_players: names,
        online_count: count,
        max_players: max,
        updated_at_ms: timestamp,
    })
}

pub(crate) fn begin_player_tracking(state: &AppState, id: &str, session: crate::lifecycle::Session) {
    if let Ok(mut trackers) = state.player_tracking.lock() {
        trackers.insert(id.into(), PlayerTracker { session: Some(session), ..Default::default() });
    }
}

pub(crate) fn reset_player_tracking(state: &AppState, id: &str, session: crate::lifecycle::Session) {
    if let Ok(mut trackers) = state.player_tracking.lock() {
        if trackers.get(id).is_some_and(|t| t.session == Some(session)) { trackers.remove(id); }
    }
}

pub(crate) fn observe_server_output(app: &AppHandle, id: &str, session: crate::lifecycle::Session, line: &str) {
    let Some(snapshot) = parse_list_response(line, now_ms()) else { return; };
    let state = app.state::<AppState>();
    // Bind the guard to a local so it is dropped before `state`.
    // A tail-position `if let` on lock() extends the temporary's lifetime
    // and produces E0597 with Rust's drop-checking rules.
    let Ok(mut trackers) = state.player_tracking.lock() else { return; };
    let Some(tracker) = trackers.get_mut(id) else { return; };
    if tracker.session != Some(session) { return; }
    let Some(requested) = tracker.request_at_ms else { return; };
    if snapshot.updated_at_ms.saturating_sub(requested) > PLAYER_LIST_TIMEOUT_MS { return; }
    tracker.snapshot = Some(snapshot);
    tracker.request_at_ms = None;
}

fn read_player_json(root: &Path, filename: &str) -> Result<Vec<PlayerRecord>, String> {
    let path = root.join(filename);
    let metadata = match fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Cannot inspect {filename}: {error}")),
    };
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(format!("{filename} must be a regular file, not a symbolic link"));
    }
    if metadata.len() > MAX_PLAYER_JSON_BYTES {
        return Err(format!("{filename} exceeds the 512 KiB display limit"));
    }
    let bytes = fs::read(&path).map_err(|e|format!("Cannot read {filename}: {e}"))?;
    if bytes.len() as u64 > MAX_PLAYER_JSON_BYTES { return Err(format!("{filename} exceeds the display limit")); }
    let mut entries: Vec<PlayerRecord> = serde_json::from_slice(&bytes)
        .map_err(|e|format!("Malformed {filename}: {e}"))?;
    entries.retain(|entry| valid_username(&entry.name) && entry.uuid.len() <= 64);
    entries.sort_by(|a,b| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()));
    Ok(entries)
}

fn whitelist_setting(root: &Path) -> Result<Option<bool>, String> {
    let path = root.join("server.properties");
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Cannot read server.properties metadata: {error}")),
    };
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_PLAYER_JSON_BYTES {
        return Err("Invalid server.properties file".into());
    }
    let data = fs::read_to_string(&path).map_err(|e|e.to_string())?;
    Ok(data.lines().filter_map(|line| {
        let line = line.trim();
        if line.starts_with('#') || line.starts_with('!') { return None; }
        let (key,value) = line.split_once('=')?;
        if key.trim() != "white-list" { return None; }
        match value.trim() { "true" => Some(true), "false" => Some(false), _ => None }
    }).last())
}

#[tauri::command]
pub fn get_player_overview(state: State<'_, AppState>, server_id: String) -> Result<PlayerOverview,String> {
    let server = storage::get(&*state.db.lock().map_err(|_|"Database busy".to_string())?, &server_id)?;
    let root = Path::new(&server.folder);
    if fs::symlink_metadata(root).map_err(|e|e.to_string())?.file_type().is_symlink() || !root.is_dir() {
        return Err("Server root must be an existing ordinary folder".into());
    }
    let (running,session) = {
        let mut processes = state.processes.lock().map_err(|_|"Process lock failed".to_string())?;
        // `try_wait` takes &mut self: a match-pattern guard cannot mutably
        // borrow its binding, even when get_mut() returned `&mut Child` (E0596).
        if let Some(child) = processes.get_mut(&server_id) {
            if child.try_wait().map_err(|e| e.to_string())?.is_none() {
                (true, Some(child.session))
            } else {
                (false, None)
            }
        } else {
            (false, None)
        }
    };
    let online = if running {
        state.player_tracking.lock().map_err(|_|"Player snapshot lock failed".to_string())?
            .get(&server_id)
            .filter(|entry|entry.session == session)
            .and_then(|entry|entry.snapshot.as_ref())
            .filter(|snapshot| now_ms().saturating_sub(snapshot.updated_at_ms) < PLAYER_LIST_TIMEOUT_MS)
            .cloned()
    } else { None };
    Ok(PlayerOverview {
        server_id,
        running,
        online,
        whitelist_enabled: whitelist_setting(root)?,
        whitelisted: read_player_json(root,"whitelist.json")?,
        operators: read_player_json(root,"ops.json")?,
    })
}

/// Issue a throttled Minecraft `list` command and associate the answer with its session.
#[tauri::command]
pub fn request_player_list(state: State<'_, AppState>, server_id: String) -> Result<(),String> {
    storage::get(&*state.db.lock().map_err(|_|"Database busy".to_string())?, &server_id)?;
    crate::lifecycle::with_input(&state.processes,&server_id,false,|stdin,session|{
        let now=now_ms();
        {
            let mut trackers=state.player_tracking.lock().map_err(|_|"Player snapshot lock failed")?;
            let tracker=trackers.get_mut(&server_id).filter(|t|t.session==Some(session)).ok_or("Server is not running")?;
            if tracker.request_at_ms.is_some_and(|at|now.saturating_sub(at) < REQUEST_COOLDOWN_MS) { return Ok(()); }
            tracker.request_at_ms=Some(now);
        }
        let result=stdin.write_all(b"list\n").and_then(|_|stdin.flush());
        if result.is_err() {
            if let Ok(mut trackers)=state.player_tracking.lock() {
                if let Some(t)=trackers.get_mut(&server_id).filter(|t|t.session==Some(session)) {t.request_at_ms=None;}
            }
        }
        result.map_err(|e|e.to_string())
    }).map(|_|())
}

#[derive(Deserialize)]
#[serde(rename_all="snake_case")]
pub enum PlayerAction {
    WhitelistAdd,
    WhitelistRemove,
    WhitelistEnable,
    WhitelistDisable,
    OpGrant,
    OpRevoke,
    Kick,
}

fn validated_command(action: PlayerAction, name: Option<&str>, confirmed: bool) -> Result<String,String> {
    let input=name.unwrap_or("").trim();
    let username = match action {
        PlayerAction::WhitelistEnable => return Ok("whitelist on".into()),
        PlayerAction::WhitelistDisable => {
            if !confirmed { return Err("Disabling the whitelist requires confirmation".into()); }
            return Ok("whitelist off".into());
        }
        _ => {
            if !valid_username(input) {return Err("Minecraft username must have 3–16 letters, numbers or underscores".into());}
            input
        }
    };
    Ok(match action {
        PlayerAction::WhitelistAdd => format!("whitelist add {username}"),
        PlayerAction::WhitelistRemove => format!("whitelist remove {username}"),
        PlayerAction::OpGrant => {
            if !confirmed {return Err("Granting operator access requires confirmation".into());}
            format!("op {username}")
        }
        PlayerAction::OpRevoke => format!("deop {username}"),
        PlayerAction::Kick => {
            if !confirmed {return Err("Kicking a player requires confirmation".into());}
            format!("kick {username}")
        }
        PlayerAction::WhitelistEnable | PlayerAction::WhitelistDisable => unreachable!(),
    })
}

#[tauri::command]
pub fn manage_player(state: State<'_, AppState>, server_id: String, action: PlayerAction, player_name: Option<String>, confirmed: bool) -> Result<(),String> {
    storage::get(&*state.db.lock().map_err(|_|"Database busy".to_string())?, &server_id)?;
    let command=validated_command(action,player_name.as_deref(),confirmed)?;
    crate::lifecycle::with_input(&state.processes,&server_id,false,|stdin,_|{
        stdin.write_all(format!("{command}\n").as_bytes()).and_then(|_|stdin.flush()).map_err(|e|e.to_string())
    }).map(|_|())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn username_rejects_console_injection() {
        for bad in ["", "ab", "has spaces", "Admin\nstop", "Notch;op", "/op Admin", "émer", "a1234567890123456"] {
            assert!(!valid_username(bad),"Accepted {bad:?}");
        }
        for good in ["Steve", "A_B_C", "x123", "Zed_1234"] { assert!(valid_username(good)); }
    }
    #[test]
    fn parses_vanilla_list_without_guessing() {
        let text="[Server thread/INFO]: There are 2 of a max of 20 players online: Steve, Alex";
        let parsed=parse_list_response(text,900).unwrap();
        assert_eq!(parsed.online_players,vec!["Steve","Alex"]);
        assert_eq!(parsed.updated_at_ms,900);
        assert_eq!(parse_list_response("There are 0 of a max of 20 players online: ",1).unwrap().online_count,0);
        assert!(parse_list_response("There are 2 of a max of 20 players online: Steve",1).is_none());
        assert!(parse_list_response("Connected players: Steve",1).is_none());
        assert!(parse_list_response("There are 21 of a max of 20 players online: Steve",1).is_none());
    }
    #[test]
    fn op_and_whitelist_disable_require_confirmation() {
        assert!(validated_command(PlayerAction::OpGrant,Some("Steve"),false).is_err());
        assert_eq!(validated_command(PlayerAction::OpGrant,Some("Steve"),true).unwrap(),"op Steve");
        assert!(validated_command(PlayerAction::WhitelistDisable,None,false).is_err());
        assert_eq!(validated_command(PlayerAction::WhitelistAdd,Some("Steve"),false).unwrap(),"whitelist add Steve");
        assert!(validated_command(PlayerAction::Kick,Some("Steve\nstop"),true).is_err());
    }
    #[test]
    fn read_only_files_never_follow_symlinks() {
        let dir=std::env::temp_dir().join(format!("mobs-player-test-{}",uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("whitelist.json"),r#"[{"name":"Steve","uuid":"abc"}]"#).unwrap();
        assert_eq!(read_player_json(&dir,"whitelist.json").unwrap()[0].name,"Steve");
        assert!(read_player_json(&dir,"ops.json").unwrap().is_empty());
        #[cfg(unix)] {
            use std::os::unix::fs::symlink;
            symlink(dir.join("whitelist.json"),dir.join("ops.json")).unwrap();
            assert!(read_player_json(&dir,"ops.json").is_err());
        }
        fs::remove_dir_all(&dir).unwrap();
    }
}
