use crate::{backups::{BackupPolicy, BackupRecord, BackupStatus, MirrorPolicy}, model::{ArchivedServer, Server, Settings}};
use rusqlite::{params, Connection};
use std::{fs, path::Path};

pub fn init_db(path: &Path) -> Result<Connection, String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    let db = Connection::open(path).map_err(|e| e.to_string())?;
    db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS servers (
      id TEXT PRIMARY KEY, name TEXT NOT NULL, folder TEXT NOT NULL UNIQUE,
      game_version TEXT NOT NULL, loader TEXT NOT NULL, loader_version TEXT NOT NULL,
      java_path TEXT NOT NULL, memory_mb INTEGER NOT NULL, launch_kind TEXT NOT NULL,
      launch_target TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS local_restore_java (
      server_id TEXT PRIMARY KEY, java_path TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS archived_servers (
      id TEXT PRIMARY KEY, name TEXT NOT NULL,
      original_path TEXT NOT NULL, archived_path TEXT NOT NULL UNIQUE,
      archived_at TEXT NOT NULL DEFAULT (datetime('now')),
      server_json TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS backup_policies (
      server_id TEXT PRIMARY KEY, interval_minutes INTEGER NOT NULL DEFAULT 0,
      keep_last INTEGER NOT NULL DEFAULT 5, backup_on_stop INTEGER NOT NULL DEFAULT 0);
    CREATE TABLE IF NOT EXISTS backup_run_status (
      server_id TEXT PRIMARY KEY, schedule_anchor_at INTEGER NOT NULL DEFAULT 0,
      last_attempt_at INTEGER, last_success_at INTEGER,
      last_result TEXT NOT NULL DEFAULT 'idle', last_trigger TEXT NOT NULL DEFAULT '',
      last_error TEXT);
    CREATE TABLE IF NOT EXISTS server_exit_reports (
      server_id TEXT PRIMARY KEY, pid INTEGER NOT NULL, exit_code INTEGER,
      reason TEXT NOT NULL, timestamp_ms INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS backups (
      creation_seq INTEGER PRIMARY KEY AUTOINCREMENT,
      id TEXT NOT NULL UNIQUE, server_id TEXT NOT NULL, server_name TEXT NOT NULL,
      created_at INTEGER NOT NULL, archive_path TEXT NOT NULL UNIQUE,
      size_bytes INTEGER NOT NULL, file_count INTEGER NOT NULL,
      sha256 TEXT NOT NULL, server_json TEXT NOT NULL);
    CREATE INDEX IF NOT EXISTS idx_backups_server_created ON backups(server_id,created_at DESC);
    CREATE TABLE IF NOT EXISTS server_launch_preferences (
      server_id TEXT PRIMARY KEY, auto_start INTEGER NOT NULL DEFAULT 0 CHECK (auto_start IN (0,1)));
    CREATE TABLE IF NOT EXISTS server_startup_arguments (
      server_id TEXT PRIMARY KEY, jvm_args TEXT NOT NULL DEFAULT '',
      server_args TEXT NOT NULL DEFAULT '');
    CREATE TABLE IF NOT EXISTS archived_startup_arguments (
      server_id TEXT PRIMARY KEY, jvm_args TEXT NOT NULL DEFAULT '',
      server_args TEXT NOT NULL DEFAULT '');
    CREATE TABLE IF NOT EXISTS playit_server_links (
      server_id TEXT PRIMARY KEY, public_address TEXT NOT NULL DEFAULT '');
    CREATE TABLE IF NOT EXISTS playit_automation (
      server_id TEXT PRIMARY KEY, auto_start INTEGER NOT NULL DEFAULT 0,
      auto_stop INTEGER NOT NULL DEFAULT 0);
    CREATE TABLE IF NOT EXISTS managed_plugins (
      server_id TEXT NOT NULL, project_id TEXT NOT NULL, version_id TEXT NOT NULL,
      version_number TEXT NOT NULL, filename TEXT NOT NULL, sha512 TEXT NOT NULL,
      PRIMARY KEY(server_id,project_id));
    CREATE TABLE IF NOT EXISTS backup_mirror_policies (
      server_id TEXT PRIMARY KEY, folder TEXT NOT NULL DEFAULT '',
      auto_export INTEGER NOT NULL DEFAULT 0,
      last_export_path TEXT, last_error TEXT);
    ").map_err(|e| e.to_string())?;
    // Existing dev.5 databases already have backup_policies; extend them without data loss.
    let has_on_stop = {
        let mut columns=db.prepare("PRAGMA table_info(backup_policies)").map_err(|e|e.to_string())?;
        let names=columns.query_map([],|r|r.get::<_,String>(1)).map_err(|e|e.to_string())?;
        names.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?.iter().any(|name|name=="backup_on_stop")
    };
    if !has_on_stop {
        db.execute("ALTER TABLE backup_policies ADD COLUMN backup_on_stop INTEGER NOT NULL DEFAULT 0",[]).map_err(|e|e.to_string())?;
    }
    // Preserve every existing field and archive. Legacy timestamps have only
    // second precision; rowid is the best available insertion-order tie-break.
    // AUTOINCREMENT makes the new order durable even after deletion or VACUUM.
    let has_creation_seq = {
        let mut columns=db.prepare("PRAGMA table_info(backups)").map_err(|e|e.to_string())?;
        let names=columns.query_map([],|r|r.get::<_,String>(1)).map_err(|e|e.to_string())?;
        names.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())?.iter().any(|name|name=="creation_seq")
    };
    if !has_creation_seq {
        let tx=db.unchecked_transaction().map_err(|e|e.to_string())?;
        tx.execute_batch("ALTER TABLE backups RENAME TO backups_legacy_st02_04;
            CREATE TABLE backups (
              creation_seq INTEGER PRIMARY KEY AUTOINCREMENT,
              id TEXT NOT NULL UNIQUE, server_id TEXT NOT NULL, server_name TEXT NOT NULL,
              created_at INTEGER NOT NULL, archive_path TEXT NOT NULL UNIQUE,
              size_bytes INTEGER NOT NULL, file_count INTEGER NOT NULL,
              sha256 TEXT NOT NULL, server_json TEXT NOT NULL);
            INSERT INTO backups (id,server_id,server_name,created_at,archive_path,size_bytes,file_count,sha256,server_json)
              SELECT id,server_id,server_name,created_at,archive_path,size_bytes,file_count,sha256,server_json
              FROM backups_legacy_st02_04 ORDER BY created_at ASC,rowid ASC;
            DROP TABLE backups_legacy_st02_04;
            CREATE INDEX idx_backups_server_created ON backups(server_id,created_at DESC);")
            .map_err(|e|e.to_string())?;
        tx.commit().map_err(|e|e.to_string())?;
    }
    db.execute("CREATE INDEX IF NOT EXISTS idx_backups_server_sequence ON backups(server_id,creation_seq DESC)",[])
        .map_err(|e|e.to_string())?;
    Ok(db)
}
/// Last unexpected process exit per registered server, persisted across MOBS restarts.
/// The report contains only bounded classification metadata, not raw console lines.
pub fn record_exit_report(db:&Connection,report:&crate::runtime::ServerExitReport)->Result<(),String>{
    db.execute("INSERT INTO server_exit_reports(server_id,pid,exit_code,reason,timestamp_ms) VALUES (?1,?2,?3,?4,?5) ON CONFLICT(server_id) DO UPDATE SET pid=excluded.pid,exit_code=excluded.exit_code,reason=excluded.reason,timestamp_ms=excluded.timestamp_ms",
        params![report.server_id,i64::from(report.pid),report.exit_code,report.reason,report.timestamp_ms as i64])
        .map_err(|e|e.to_string())?;
    Ok(())
}
pub fn exit_reports(db:&Connection)->Result<Vec<crate::runtime::ServerExitReport>,String>{
    let mut query=db.prepare("SELECT r.server_id,r.pid,r.exit_code,r.reason,r.timestamp_ms FROM server_exit_reports r JOIN servers s ON s.id=r.server_id ORDER BY r.timestamp_ms DESC")
        .map_err(|e|e.to_string())?;
    let result=query.query_map([],|row|{
        Ok(crate::runtime::ServerExitReport{server_id:row.get(0)?,pid:row.get(1)?,exit_code:row.get(2)?,
            unexpected:true,reason:row.get(3)?,timestamp_ms:row.get(4)?})
    }).map_err(|e|e.to_string())?;
    result.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
}
pub fn delete_exit_report(db:&Connection,id:&str)->Result<(),String>{
    db.execute("DELETE FROM server_exit_reports WHERE server_id=?1",params![id]).map_err(|e|e.to_string())?;
    Ok(())
}
// rc.8 generated these markers itself. Local restore descendants keep
// the name suffix even if their newly generated folder name is truncated.
// Never use a marker as evidence of trust. Only a local choice for this
// exact server and executable can authorize a previously restored path.
fn restored_origin(server:&Server)->bool {
    server.name.contains(" (cloud restored)") ||
        server.folder.rsplit(['/', '\\']).next().is_some_and(|s|s.contains("-cloud-restored-"))
}

fn guard_restored_java(db:&Connection,server:&mut Server)->Result<(),String>{
    if restored_origin(server) && !server.java_path.is_empty() {
        let approved:bool=db.query_row(
            "SELECT EXISTS(SELECT 1 FROM local_restore_java WHERE server_id=?1 AND java_path=?2)",
            params![server.id,server.java_path],|row|row.get(0)).map_err(|e|e.to_string())?;
        if !approved {server.java_path.clear();}
    }
    Ok(())
}

fn remember_local_java(db:&Connection,id:&str,path:&str)->Result<(),String>{
    db.execute("INSERT INTO local_restore_java(server_id,java_path) VALUES (?1,?2)
        ON CONFLICT(server_id) DO UPDATE SET java_path=excluded.java_path",
        params![id,path]).map_err(|e|e.to_string())?;
    Ok(())
}

/// Caller passes a local preference or a guarded local backup record.
/// Ordinary inserts and legacy rows never grant trust to manifest metadata.
pub fn insert_restored(db:&Connection,server:&Server)->Result<(),String>{
    let tx=db.unchecked_transaction().map_err(|e|e.to_string())?;
    insert(&tx,server)?;
    if restored_origin(server) && !server.java_path.is_empty() {
        remember_local_java(&tx,&server.id,&server.java_path)?;
    }
    tx.commit().map_err(|e|e.to_string())
}

pub fn all(db: &Connection) -> Result<Vec<Server>, String> {
    // One indexed lookup per row in SQLite, including the autostart read path.
    let mut stmt = db.prepare("SELECT s.id,s.name,s.folder,s.game_version,s.loader,s.loader_version,
        s.java_path,s.memory_mb,s.launch_kind,s.launch_target,j.server_id IS NOT NULL
        FROM servers s LEFT JOIN local_restore_java j ON j.server_id=s.id AND j.java_path=s.java_path
        ORDER BY s.name COLLATE NOCASE").map_err(|e| e.to_string())?;
    let rows = stmt.query_map([], |r| {
        let mut server=Server {
            id: r.get(0)?, name: r.get(1)?, folder: r.get(2)?, game_version: r.get(3)?,
            loader: r.get(4)?, loader_version: r.get(5)?, java_path: r.get(6)?,
            memory_mb: r.get(7)?, launch_kind: r.get(8)?, launch_target: r.get(9)?,
        };
        if !r.get::<_,bool>(10)? && restored_origin(&server) {server.java_path.clear();}
        Ok(server)
    }).map_err(|e|e.to_string())?;
    rows.collect::<Result<Vec<_>,_>>().map_err(|e| e.to_string())
}
pub fn get(db: &Connection, id: &str) -> Result<Server, String> {
    all(db)?.into_iter().find(|s| s.id == id).ok_or_else(|| "Sunucu bulunamadı".into())
}
pub fn insert(db: &Connection, server: &Server) -> Result<(), String> {
    db.execute("INSERT INTO servers VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![
        server.id, server.name, server.folder, server.game_version, server.loader,
        server.loader_version, server.java_path, server.memory_mb, server.launch_kind, server.launch_target,
    ]).map_err(|e| e.to_string())?;
    Ok(())
}
/// Autostart is opt-in per registered server; existing installations remain OFF.
/// The OS must launch MOBS at sign-in; this preference never installs an OS service.
pub fn server_autostart(db:&Connection,id:&str)->Result<bool,String>{
    get(db,id)?; // Reject unknown, deleted and archived server IDs.
    match db.query_row("SELECT auto_start FROM server_launch_preferences WHERE server_id=?1",params![id],|r|r.get::<_,i64>(0)) {
        Ok(value)=>Ok(value==1),
        Err(rusqlite::Error::QueryReturnedNoRows)=>Ok(false),
        Err(e)=>Err(e.to_string()),
    }
}
pub fn set_server_autostart(db:&Connection,id:&str,enabled:bool)->Result<(),String>{
    get(db,id)?;
    db.execute("INSERT INTO server_launch_preferences (server_id,auto_start) VALUES (?1,?2) ON CONFLICT(server_id) DO UPDATE SET auto_start=excluded.auto_start",
        params![id,enabled as i64]).map_err(|e|e.to_string())?;
    Ok(())
}
pub fn autostart_servers(db:&Connection)->Result<Vec<String>,String>{
    let mut stmt=db.prepare("SELECT p.server_id FROM server_launch_preferences p JOIN servers s ON s.id=p.server_id WHERE p.auto_start=1 ORDER BY s.name COLLATE NOCASE,s.id")
        .map_err(|e|e.to_string())?;
    let rows=stmt.query_map([],|r|r.get::<_,String>(0)).map_err(|e|e.to_string())?;
    rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
}
pub fn server_launch_arguments(db:&Connection,id:&str)->Result<crate::launch_preferences::ServerLaunchArguments,String>{
    get(db,id)?;
    let row=db.query_row("SELECT jvm_args,server_args FROM server_startup_arguments WHERE server_id=?1",params![id],|row|Ok((row.get::<_,String>(0)?,row.get::<_,String>(1)?)));
    let (jvm_args,server_args)=match row {
        Ok(prefs)=>prefs,
        Err(rusqlite::Error::QueryReturnedNoRows)=>(String::new(),String::new()),
        Err(e)=>return Err(e.to_string()),
    };
    Ok(crate::launch_preferences::ServerLaunchArguments{server_id:id.into(),jvm_args,server_args})
}
pub fn set_server_launch_arguments(db:&Connection,id:&str,jvm_args:&str,server_args:&str)->Result<(),String>{
    get(db,id)?;
    db.execute("INSERT INTO server_startup_arguments (server_id,jvm_args,server_args) VALUES (?1,?2,?3) ON CONFLICT(server_id) DO UPDATE SET jvm_args=excluded.jvm_args,server_args=excluded.server_args",
        params![id,jvm_args,server_args]).map_err(|e|e.to_string())?;
    Ok(())
}
pub fn set_server_java_path(db:&Connection,id:&str,path:&str)->Result<(),String>{
    let tx=db.unchecked_transaction().map_err(|e|e.to_string())?;
    let changed=tx.execute("UPDATE servers SET java_path=?2 WHERE id=?1",params![id,path]).map_err(|e|e.to_string())?;
    if changed!=1 {return Err("Server not found".into());}
    remember_local_java(&tx,id,path)?;
    tx.commit().map_err(|e|e.to_string())
}
pub fn delete(db: &Connection, id: &str) -> Result<(), String> {
    let tx=db.unchecked_transaction().map_err(|e|e.to_string())?;
    let changed=tx.execute("DELETE FROM servers WHERE id = ?1",params![id]).map_err(|e|e.to_string())?;
    if changed!=1 {return Err("Server not found".into());}
    tx.execute("DELETE FROM server_launch_preferences WHERE server_id=?1",params![id]).map_err(|e|e.to_string())?;
    tx.execute("DELETE FROM server_startup_arguments WHERE server_id=?1",params![id]).map_err(|e|e.to_string())?;
    tx.execute("DELETE FROM local_restore_java WHERE server_id=?1",params![id]).map_err(|e|e.to_string())?;
    delete_exit_report(&tx,id)?;
    tx.commit().map_err(|e|e.to_string())
}
/// Archive metadata and deletion of the active row must commit together.
pub fn archive(db: &Connection, server: &Server, archived_path: &Path) -> Result<(), String> {
    let json = serde_json::to_string(server).map_err(|e|e.to_string())?;
    let tx = db.unchecked_transaction().map_err(|e|e.to_string())?;
    tx.execute("INSERT INTO archived_servers (id,name,original_path,archived_path,server_json) VALUES (?1,?2,?3,?4,?5)",
        params![server.id,server.name,server.folder,archived_path.to_string_lossy().as_ref(),json])
        .map_err(|e|e.to_string())?;
    let count=tx.execute("DELETE FROM servers WHERE id=?1", params![server.id]).map_err(|e|e.to_string())?;
    if count!=1 { return Err("Server disappeared during archiving".into()); }
    delete_exit_report(&tx,&server.id)?;
    // Archiving a server preserves its custom startup flags, but never its
    // automatic-start checkbox. Restoring is a separate user action.
    tx.execute("INSERT INTO archived_startup_arguments(server_id,jvm_args,server_args) SELECT server_id,jvm_args,server_args FROM server_startup_arguments WHERE server_id=?1",
        params![server.id]).map_err(|e|e.to_string())?;
    tx.execute("DELETE FROM server_startup_arguments WHERE server_id=?1",params![server.id]).map_err(|e|e.to_string())?;
    tx.execute("DELETE FROM server_launch_preferences WHERE server_id=?1",params![server.id]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e|e.to_string())
}

pub fn archived(db:&Connection)->Result<Vec<ArchivedServer>,String>{
    let mut stmt=db.prepare("SELECT id,name,original_path,archived_path,archived_at FROM archived_servers ORDER BY archived_at DESC")
        .map_err(|e|e.to_string())?;
    let rows=stmt.query_map([],|r|Ok(ArchivedServer{
        id:r.get(0)?,name:r.get(1)?,original_path:r.get(2)?,archived_path:r.get(3)?,archived_at:r.get(4)?,
    })).map_err(|e|e.to_string())?;
    rows.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
}

pub fn archived_record(db:&Connection,id:&str)->Result<(ArchivedServer,Server),String>{
    let mut stmt=db.prepare("SELECT name,original_path,archived_path,archived_at,server_json FROM archived_servers WHERE id=?1")
        .map_err(|e|e.to_string())?;
    let record=stmt.query_row(params![id],|r|{
        let archive=ArchivedServer{id:id.to_string(),name:r.get(0)?,original_path:r.get(1)?,archived_path:r.get(2)?,archived_at:r.get(3)?};
        Ok((archive,r.get::<_,String>(4)?))
    }).map_err(|e|format!("Archive not found: {e}"))?;
    let mut server:Server=serde_json::from_str(&record.1).map_err(|e|format!("Invalid archived server metadata: {e}"))?;
    if server.id!=id || server.folder!=record.0.original_path || server.name!=record.0.name {
        return Err("Archive metadata does not match its server".into());
    }
    guard_restored_java(db,&mut server)?;
    Ok((record.0,server))
}

pub fn restore_archived(db:&Connection,id:&str,server:&Server)->Result<(),String>{
    let tx=db.unchecked_transaction().map_err(|e|e.to_string())?;
    tx.execute("INSERT INTO servers VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![
        server.id,server.name,server.folder,server.game_version,server.loader,
        server.loader_version,server.java_path,server.memory_mb,server.launch_kind,server.launch_target,
    ]).map_err(|e|e.to_string())?;
    if tx.execute("DELETE FROM archived_servers WHERE id=?1",params![id]).map_err(|e|e.to_string())? != 1 {
        return Err("Archived entry disappeared".into());
    }
    tx.execute("INSERT INTO server_startup_arguments(server_id,jvm_args,server_args) SELECT server_id,jvm_args,server_args FROM archived_startup_arguments WHERE server_id=?1",
        params![id]).map_err(|e|e.to_string())?;
    tx.execute("DELETE FROM archived_startup_arguments WHERE server_id=?1",params![id]).map_err(|e|e.to_string())?;
    tx.commit().map_err(|e|e.to_string())
}

pub fn insert_backup(db:&Connection,record:&BackupRecord,server:&Server)->Result<(),String>{
    let json=serde_json::to_string(server).map_err(|e|e.to_string())?;
    db.execute("INSERT INTO backups (id,server_id,server_name,created_at,archive_path,size_bytes,file_count,sha256,server_json) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![record.id,record.server_id,record.server_name,record.created_at,record.archive_path,record.size_bytes,record.file_count,record.sha256,json])
        .map_err(|e|e.to_string())?;
    Ok(())
}
pub fn backups(db:&Connection)->Result<Vec<BackupRecord>,String>{
    let mut query=db.prepare("SELECT id,server_id,server_name,created_at,archive_path,size_bytes,file_count,sha256 FROM backups ORDER BY creation_seq DESC").map_err(|e|e.to_string())?;
    let result=query.query_map([],|r|Ok(BackupRecord{id:r.get(0)?,server_id:r.get(1)?,server_name:r.get(2)?,created_at:r.get(3)?,archive_path:r.get(4)?,size_bytes:r.get(5)?,file_count:r.get(6)? ,sha256:r.get(7)?})).map_err(|e|e.to_string())?;
    result.collect::<Result<Vec<_>,_>>().map_err(|e|e.to_string())
}
pub fn backup_record(db:&Connection,id:&str)->Result<(BackupRecord,Server),String>{
    let record=db.query_row("SELECT id,server_id,server_name,created_at,archive_path,size_bytes,file_count,sha256,server_json FROM backups WHERE id=?1",params![id],|r|{
        Ok((BackupRecord{id:r.get(0)?,server_id:r.get(1)?,server_name:r.get(2)?,created_at:r.get(3)?,archive_path:r.get(4)?,size_bytes:r.get(5)?,file_count:r.get(6)?,sha256:r.get(7)?},r.get::<_,String>(8)?))
    }).map_err(|e|e.to_string())?;
    let mut server:Server=serde_json::from_str(&record.1).map_err(|e|e.to_string())?;
    guard_restored_java(db,&mut server)?;
    Ok((record.0,server))
}
pub fn old_backups(db:&Connection,id:&str,keep:u32)->Result<Vec<BackupRecord>,String>{
    Ok(backups(db)?.into_iter().filter(|r|r.server_id==id).skip(keep.max(1) as usize).collect())
}
/// Delete the index entry before unlinking the archive: an SQLite failure
/// must never destroy a registered backup. The caller holds the DB and backup
/// locks. If unlink fails, restore the exact original row (including its order
/// and unsanitized JSON). A crash between operations can leave an orphan ZIP,
/// not a registered entry whose data was silently destroyed.
pub fn delete_backup(db:&Connection,record:&BackupRecord,remove:impl FnOnce()->Result<(),String>)->Result<(),String>{
    let (sequence,json):(i64,String)=db.query_row("SELECT creation_seq,server_json FROM backups WHERE id=?1",
        params![record.id],|r|Ok((r.get(0)?,r.get(1)?))).map_err(|e|e.to_string())?;
    if db.execute("DELETE FROM backups WHERE id=?1",params![record.id]).map_err(|e|e.to_string())?!=1 {
        return Err("Backup record disappeared".into());
    }
    if let Err(error)=remove(){
        if let Err(restore)=db.execute("INSERT INTO backups (creation_seq,id,server_id,server_name,created_at,archive_path,size_bytes,file_count,sha256,server_json) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![sequence,record.id,record.server_id,record.server_name,record.created_at,record.archive_path,record.size_bytes,record.file_count,record.sha256,json]){
            return Err(format!("Could not delete backup file: {error}; could not restore its database record: {restore}. Recover the archive at {}",record.archive_path));
        }
        return Err(format!("Could not delete backup file: {error}"));
    }
    Ok(())
}
pub fn backup_policy(db:&Connection,id:&str)->Result<BackupPolicy,String>{
    let result=db.query_row("SELECT interval_minutes,keep_last,backup_on_stop FROM backup_policies WHERE server_id=?1",params![id],|r|Ok((r.get(0)?,r.get(1)?,r.get::<_,i64>(2)?!=0)));
    match result {
        Ok((interval_minutes,keep_last,backup_on_stop))=>Ok(BackupPolicy{server_id:id.into(),interval_minutes,keep_last,backup_on_stop}),
        Err(rusqlite::Error::QueryReturnedNoRows)=>Ok(BackupPolicy{server_id:id.into(),interval_minutes:0,keep_last:5,backup_on_stop:false}),
        Err(e)=>Err(e.to_string())
    }
}
pub fn set_backup_policy(db:&Connection,policy:&BackupPolicy)->Result<(),String>{
    let old=backup_policy(db,&policy.server_id)?;
    db.execute("INSERT INTO backup_policies (server_id,interval_minutes,keep_last,backup_on_stop) VALUES (?1,?2,?3,?4) ON CONFLICT(server_id) DO UPDATE SET interval_minutes=excluded.interval_minutes,keep_last=excluded.keep_last,backup_on_stop=excluded.backup_on_stop",
        params![policy.server_id,policy.interval_minutes,policy.keep_last,policy.backup_on_stop as i32]).map_err(|e|e.to_string())?;
    // Start a newly enabled/changed schedule from now, not from the Unix epoch.
    if old.interval_minutes!=policy.interval_minutes {
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
        db.execute("INSERT INTO backup_run_status(server_id,schedule_anchor_at) VALUES (?1,?2) ON CONFLICT(server_id) DO UPDATE SET schedule_anchor_at=excluded.schedule_anchor_at",
            params![policy.server_id,now]).map_err(|e|e.to_string())?;
    }
    Ok(())
}
/// Only attempt interval backups when no newer backup, attempt, or policy change exists.
/// Failed/running attempts are retried at most once per configured interval.
pub fn due_backups(db:&Connection,now:i64)->Result<Vec<String>,String>{
    let mut stmt=db.prepare("SELECT p.server_id FROM backup_policies p JOIN servers s ON s.id=p.server_id WHERE p.interval_minutes>0 AND MAX(COALESCE((SELECT MAX(created_at) FROM backups b WHERE b.server_id=p.server_id),0),COALESCE((SELECT last_attempt_at FROM backup_run_status q WHERE q.server_id=p.server_id),0),COALESCE((SELECT schedule_anchor_at FROM backup_run_status q WHERE q.server_id=p.server_id),0)) <= ?1 - p.interval_minutes*60 ORDER BY p.server_id").map_err(|e|e.to_string())?;
    let rows=stmt.query_map(params![now],|r|r.get(0)).map_err(|e|e.to_string())?;
    rows.collect::<Result<Vec<String>,_>>().map_err(|e|e.to_string())
}
pub fn note_backup_run(db:&Connection,id:&str,at:i64,result:&str,trigger:&str,error:Option<&str>)->Result<(),String>{
    db.execute("INSERT INTO backup_run_status(server_id,last_attempt_at,last_success_at,last_result,last_trigger,last_error) VALUES (?1,?2,CASE WHEN ?3='success' THEN ?2 ELSE NULL END,?3,?4,?5) ON CONFLICT(server_id) DO UPDATE SET last_attempt_at=excluded.last_attempt_at,last_success_at=COALESCE(excluded.last_success_at,backup_run_status.last_success_at),last_result=excluded.last_result,last_trigger=excluded.last_trigger,last_error=excluded.last_error",
        params![id,at,result,trigger,error]).map_err(|e|e.to_string())?;
    Ok(())
}
pub fn backup_status(db:&Connection,id:&str)->Result<BackupStatus,String>{
    let policy=backup_policy(db,id)?;
    let latest_backup:Option<i64>=db.query_row("SELECT MAX(created_at) FROM backups WHERE server_id=?1",params![id],|r|r.get(0)).map_err(|e|e.to_string())?;
    let row=db.query_row("SELECT schedule_anchor_at,last_attempt_at,last_success_at,last_result,last_trigger,last_error FROM backup_run_status WHERE server_id=?1",params![id],|r|{
        Ok((r.get::<_,i64>(0)?,r.get::<_,Option<i64>>(1)?,r.get::<_,Option<i64>>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?,r.get::<_,Option<String>>(5)?))
    });
    let (anchor,last_attempt_at,last_success_at,last_result,last_trigger,last_error)=match row {
        Ok(values)=>values,
        Err(rusqlite::Error::QueryReturnedNoRows)=>(0,None,None,"idle".to_string(),String::new(),None),
        Err(e)=>return Err(e.to_string()),
    };
    // dev.5 backups predate run-status rows; show their creation date as the
    // last successful backup only before a run is recorded. A failed first
    // retention attempt can leave a valid archive without being a successful run.
    let last_success_at=last_success_at.or_else(||if last_attempt_at.is_none(){latest_backup}else{None});
    let next_due_at=if policy.interval_minutes==0 {None}else{
        let base=anchor.max(last_attempt_at.unwrap_or(0)).max(latest_backup.unwrap_or(0));
        Some(base.saturating_add(i64::from(policy.interval_minutes)*60))
    };
    Ok(BackupStatus{server_id:id.into(),last_attempt_at,last_success_at,last_result,last_trigger,last_error,next_due_at})
}

pub fn read_settings(data_dir: &Path) -> Result<Settings, String> {
    let path = data_dir.join("settings.json");
    if !path.exists() { return Ok(Settings::default()); }
    let data = fs::read(&path).map_err(|e| e.to_string())?;
    serde_json::from_slice(&data).map_err(|e| format!("Ayar dosyası okunamadı: {e}"))
}
pub fn save_settings(data_dir: &Path, settings: &Settings) -> Result<(), String> {
    if settings.memory_mb < 512 || settings.memory_mb > 65536 {return Err("RAM 512–65536 MB olmalı".into());}
    if !["en", "tr"].contains(&settings.language.as_str()) || (settings.theme != "dark" && settings.theme != "system") {return Err("Bu sürümde seçilen dil veya tema desteklenmiyor".into());}
    fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let tmp = data_dir.join("settings.json.tmp");
    fs::write(&tmp, serde_json::to_vec_pretty(settings).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    fs::rename(&tmp, data_dir.join("settings.json")).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_restore_paths_stay_quarantined_until_local_selection() {
        let root=std::env::temp_dir().join(format!("mobs-old-java-{}",uuid::Uuid::new_v4()));
        let path=root.join("state.sqlite3");
        let db=init_db(&path).unwrap();
        let old=Server{id:"old".into(),name:"Example (cloud restored) (restored)".into(),
            folder:"example-restored-aabbccdd".into(),game_version:"1.21".into(),loader:"paper".into(),
            loader_version:"1".into(),java_path:"manifest-only".into(),memory_mb:1024,
            launch_kind:"jar".into(),launch_target:"server.jar".into()};
        insert(&db,&old).unwrap();
        set_server_autostart(&db,&old.id,true).unwrap();
        let backup=BackupRecord{id:"backup".into(),server_id:old.id.clone(),server_name:old.name.clone(),
            created_at:1,archive_path:"legacy.zip".into(),size_bytes:1,file_count:1,sha256:"fixture".into()};
        insert_backup(&db,&backup,&old).unwrap();
        let local=Server{id:"ordinary".into(),name:"Ordinary".into(),folder:"ordinary".into(),..old.clone()};
        insert(&db,&local).unwrap();
        let local_copy=BackupRecord{id:"ordinary-backup".into(),server_id:local.id.clone(),
            archive_path:"ordinary.zip".into(),..backup.clone()};
        insert_backup(&db,&local_copy,&local).unwrap();
        let other=Server{id:"other".into(),name:"Old".into(),folder:"old-cloud-restored-12345678".into(),..old.clone()};
        insert(&db,&other).unwrap();
        archive(&db,&other,Path::new("archived")).unwrap();
        drop(db);
        let db=init_db(&path).unwrap();
        assert_eq!(autostart_servers(&db).unwrap(),vec![old.id.clone()]);
        assert!(get(&db,&old.id).unwrap().java_path.is_empty());
        assert!(archived_record(&db,&other.id).unwrap().1.java_path.is_empty());
        assert!(backup_record(&db,&backup.id).unwrap().1.java_path.is_empty());
        assert_eq!(get(&db,&local.id).unwrap().java_path,local.java_path);
        assert_eq!(backup_record(&db,&local_copy.id).unwrap().1.java_path,local.java_path);
        set_server_java_path(&db,&old.id,"local-java").unwrap();
        drop(db);
        let db=init_db(&path).unwrap();
        assert_eq!(get(&db,&old.id).unwrap().java_path,"local-java");
        assert!(backup_record(&db,&backup.id).unwrap().1.java_path.is_empty());
        drop(db);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn archived_server_roundtrip_preserves_metadata() {
        let dbpath=std::env::temp_dir().join(format!("mobs-archive-test-{}.sqlite3",uuid::Uuid::new_v4()));
        let db=init_db(&dbpath).unwrap();
        let server=Server{
            id:"test-id".into(),name:"Archive Test".into(),folder:"/tmp/mobs-test-server".into(),
            game_version:"26.3".into(),loader:"fabric".into(),loader_version:"0.18.0".into(),
            java_path:"java".into(),memory_mb:2048,launch_kind:"jar".into(),launch_target:"server.jar".into(),
        };
        insert(&db,&server).unwrap();
        archive(&db,&server,Path::new("/tmp/mobs-test-server.mobs-archived-id")).unwrap();
        assert!(all(&db).unwrap().is_empty());
        assert_eq!(archived(&db).unwrap().len(),1);
        let (entry,record)=archived_record(&db,"test-id").unwrap();
        assert_eq!(entry.name,"Archive Test");
        assert_eq!(record.memory_mb,2048);
        restore_archived(&db,"test-id",&record).unwrap();
        assert!(archived(&db).unwrap().is_empty());
        assert_eq!(get(&db,"test-id").unwrap().name,"Archive Test");
        drop(db);
        let _=fs::remove_file(dbpath);
    }
}

#[cfg(test)]
mod backup_tests {
    use super::*;
    use uuid::Uuid;
    fn retention_fixture(root:&Path)->Server{
        Server{id:"retention-server".into(),name:"Fixture".into(),folder:root.to_string_lossy().into(),
            game_version:"1.21".into(),loader:"fabric".into(),loader_version:"1".into(),
            java_path:"java".into(),memory_mb:2048,launch_kind:"jar".into(),launch_target:"server.jar".into()}
    }
    fn retention_record(server:&Server,id:&str,at:i64)->BackupRecord{
        BackupRecord{id:id.into(),server_id:server.id.clone(),server_name:server.name.clone(),
            created_at:at,archive_path:format!("{id}.zip"),size_bytes:42,file_count:1,sha256:"a".repeat(64)}
    }
    #[test]
    fn st02_04_same_second_retention_uses_creation_order(){
        for ids in [["ffffffff","00000000","aaaaaaaa"],["00000000","aaaaaaaa","ffffffff"]]{
            let db=init_db(Path::new(":memory:")).unwrap();
            let server=retention_fixture(Path::new("fixture"));
            for (i,id) in ids.iter().enumerate(){
                insert_backup(&db,&retention_record(&server,id,100),&server).unwrap();
                let ordered=backups(&db).unwrap().into_iter().map(|r|r.id).collect::<Vec<_>>();
                assert_eq!(ordered,ids[..=i].iter().rev().copied().collect::<Vec<_>>());
                let pruned=old_backups(&db,&server.id,1).unwrap();
                assert_eq!(pruned.into_iter().map(|r|r.id).collect::<Vec<_>>(),ids[..i].iter().rev().copied().collect::<Vec<_>>());
            }
            assert_eq!(old_backups(&db,&server.id,2).unwrap()[0].id,ids[0]);
        }
    }
    #[test]
    fn st02_04_legacy_rows_migrate_losslessly_and_order_survives_reopen(){
        let root=std::env::temp_dir().join(format!("mobs-retention-migration-{}",Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let path=root.join("old.sqlite3");
        let server=retention_fixture(&root);
        let original=retention_record(&server,"z-old",100);
        let second=retention_record(&server,"a-new",100);
        let json=serde_json::to_string(&server).unwrap();
        {
            let old=Connection::open(&path).unwrap();
            old.execute_batch("CREATE TABLE backups (id TEXT PRIMARY KEY,server_id TEXT NOT NULL,server_name TEXT NOT NULL,created_at INTEGER NOT NULL,archive_path TEXT NOT NULL UNIQUE,size_bytes INTEGER NOT NULL,file_count INTEGER NOT NULL,sha256 TEXT NOT NULL,server_json TEXT NOT NULL); CREATE INDEX idx_backups_server_created ON backups(server_id,created_at DESC);").unwrap();
            for r in [&original,&second]{
                old.execute("INSERT INTO backups VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",params![r.id,r.server_id,r.server_name,r.created_at,r.archive_path,r.size_bytes,r.file_count,r.sha256,json]).unwrap();
            }
        }
        {
            let db=init_db(&path).unwrap();
            for expected in [&original,&second]{
                let actual=backup_record(&db,&expected.id).unwrap();
                assert_eq!(serde_json::to_value(actual.0).unwrap(),serde_json::to_value(expected).unwrap());
                assert_eq!(serde_json::to_value(actual.1).unwrap(),serde_json::to_value(&server).unwrap());
            }
            assert_eq!(backups(&db).unwrap().iter().map(|r|r.id.as_str()).collect::<Vec<_>>(),["a-new","z-old"]);
            insert_backup(&db,&retention_record(&server,"m-newest",100),&server).unwrap();
            db.execute_batch("VACUUM").unwrap();
        }
        let db=init_db(&path).unwrap();
        assert_eq!(backups(&db).unwrap().iter().map(|r|r.id.as_str()).collect::<Vec<_>>(),["m-newest","a-new","z-old"]);
        assert_eq!(old_backups(&db,&server.id,2).unwrap()[0].id,"z-old");
        drop(db);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn old_backup_policy_database_migrates_without_erasing_preferences(){
        let root=std::env::temp_dir().join(format!("mobs-backup-migration-{}",Uuid::new_v4()));
        fs::create_dir_all(&root).unwrap();
        let path=root.join("old.sqlite3");
        {
            let old=Connection::open(&path).unwrap();
            old.execute_batch("CREATE TABLE backup_policies (server_id TEXT PRIMARY KEY,interval_minutes INTEGER NOT NULL DEFAULT 0,keep_last INTEGER NOT NULL DEFAULT 5); INSERT INTO backup_policies (server_id,interval_minutes,keep_last) VALUES ('legacy',360,7);").unwrap();
        }
        let db=init_db(&path).unwrap();
        let policy=backup_policy(&db,"legacy").unwrap();
        assert_eq!(policy.interval_minutes,360);
        assert_eq!(policy.keep_last,7);
        assert!(!policy.backup_on_stop);
        set_backup_policy(&db,&BackupPolicy{server_id:"legacy".into(),interval_minutes:360,keep_last:7,backup_on_stop:true}).unwrap();
        assert!(backup_policy(&db,"legacy").unwrap().backup_on_stop);
        drop(db);
        let db=init_db(&path).unwrap();
        assert!(backup_policy(&db,"legacy").unwrap().backup_on_stop);
        drop(db);
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn backup_policy_defaults_and_due_schedule() {
        let dir=std::env::temp_dir().join(format!("mobs-policy-test-{}",Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let db=init_db(&dir.join("mobs.sqlite3")).unwrap();
        let server=Server{id:Uuid::new_v4().to_string(),name:"Test".into(),folder:dir.join("server").to_string_lossy().into(),game_version:"1.21".into(),loader:"fabric".into(),loader_version:"0.16".into(),java_path:"java".into(),memory_mb:2048,launch_kind:"jar".into(),launch_target:"fabric-server-launch.jar".into()};
        insert(&db,&server).unwrap();
        assert_eq!(backup_policy(&db,&server.id).unwrap().interval_minutes,0);
        assert!(due_backups(&db,1_000_000).unwrap().is_empty());
        set_backup_policy(&db,&BackupPolicy{server_id:server.id.clone(),interval_minutes:60,keep_last:3,backup_on_stop:true}).unwrap();
        assert_eq!(backup_policy(&db,&server.id).unwrap().keep_last,3);
        let now=std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
        assert!(due_backups(&db,now+60).unwrap().is_empty());
        assert_eq!(due_backups(&db,now+3602).unwrap(),vec![server.id.clone()]);
        note_backup_run(&db,&server.id,now+3602,"skipped_running","interval",Some("Running")).unwrap();
        assert!(due_backups(&db,now+3603).unwrap().is_empty());
        assert_eq!(due_backups(&db,now+7203).unwrap(),vec![server.id.clone()]);
        note_backup_run(&db,&server.id,now+7203,"success","stop",None).unwrap();
        let status=backup_status(&db,&server.id).unwrap();
        assert_eq!(status.last_result,"success");
        assert_eq!(status.last_trigger,"stop");
        assert_eq!(status.last_success_at,Some(now+7203));
        assert_eq!(status.next_due_at,Some(now+7203+3600));
        drop(db);fs::remove_dir_all(dir).unwrap();
    }
}

// Separate settings keep older installations compatible without mutating existing tables.
pub fn mirror_policy(db:&Connection,id:&str)->Result<MirrorPolicy,String>{
    let result=db.query_row("SELECT folder,auto_export,last_export_path,last_error FROM backup_mirror_policies WHERE server_id=?1",params![id],|r|{
        Ok(MirrorPolicy{server_id:id.into(),folder:r.get(0)?,auto_export:r.get::<_,i64>(1)?!=0,last_export_path:r.get(2)?,last_error:r.get(3)?})
    });
    match result {
        Ok(x)=>Ok(x),
        Err(rusqlite::Error::QueryReturnedNoRows)=>Ok(MirrorPolicy{server_id:id.into(),folder:String::new(),auto_export:false,last_export_path:None,last_error:None}),
        Err(e)=>Err(e.to_string())
    }
}
pub fn save_mirror_policy(db:&Connection,policy:&MirrorPolicy)->Result<(),String>{
    db.execute("INSERT INTO backup_mirror_policies(server_id,folder,auto_export,last_export_path,last_error) VALUES (?1,?2,?3,NULL,NULL)         ON CONFLICT(server_id) DO UPDATE SET folder=excluded.folder,auto_export=excluded.auto_export,last_export_path=NULL,last_error=NULL",
        params![policy.server_id,policy.folder,policy.auto_export as i32]).map_err(|e|e.to_string())?;
    Ok(())
}
pub fn note_mirror_result(db:&Connection,id:&str,success_path:Option<&str>,error:Option<&str>)->Result<(),String>{
    db.execute("UPDATE backup_mirror_policies SET last_export_path=CASE WHEN ?2 IS NULL THEN last_export_path ELSE ?2 END,last_error=?3 WHERE server_id=?1",
        params![id,success_path,error]).map_err(|e|e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod server_autostart_tests {
    use super::*;
    use uuid::Uuid;
    fn example(id:&str,name:&str)->Server {
        Server{id:id.into(),name:name.into(),folder:format!("/tmp/mobs-startup-{id}"),game_version:"1.21".into(),
            loader:"paper".into(),loader_version:"1.21".into(),java_path:"java".into(),
            memory_mb:2048,launch_kind:"jar".into(),launch_target:"server.jar".into()}
    }
    #[test]
    fn default_off_and_per_server_selection(){
        let db=init_db(Path::new(":memory:")).unwrap();
        insert(&db,&example("alpha","Alpha")).unwrap();
        insert(&db,&example("beta","Beta")).unwrap();
        assert!(!server_autostart(&db,"alpha").unwrap());
        assert!(!server_autostart(&db,"beta").unwrap());
        assert!(autostart_servers(&db).unwrap().is_empty());
        set_server_autostart(&db,"beta",true).unwrap();
        assert_eq!(autostart_servers(&db).unwrap(),vec!["beta"]);
        assert!(!server_autostart(&db,"alpha").unwrap());
        set_server_autostart(&db,"beta",false).unwrap();
        assert!(autostart_servers(&db).unwrap().is_empty());
    }
    #[test]
    fn nonexistent_ids_cannot_enable_autostart(){
        let db=init_db(Path::new(":memory:")).unwrap();
        assert!(set_server_autostart(&db,"missing",true).is_err());
        assert!(server_autostart(&db,"missing").is_err());
        assert!(autostart_servers(&db).unwrap().is_empty());
    }
    #[test]
    fn preferences_survive_database_reopening_and_legacy_migration(){
        let dir=std::env::temp_dir().join(format!("mobs-auto-test-{}",Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let dbpath=dir.join("mobs.sqlite3");
        let db=init_db(&dbpath).unwrap();
        insert(&db,&example("alpha","Alpha")).unwrap();
        drop(db);
        let db=init_db(&dbpath).unwrap();
        assert!(!server_autostart(&db,"alpha").unwrap());
        set_server_autostart(&db,"alpha",true).unwrap();
        drop(db);
        let db=init_db(&dbpath).unwrap();
        assert!(server_autostart(&db,"alpha").unwrap());
        assert_eq!(autostart_servers(&db).unwrap(),vec!["alpha"]);
        drop(db);
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn deleting_server_removes_its_preference(){
        let db=init_db(Path::new(":memory:")).unwrap();
        insert(&db,&example("alpha","Alpha")).unwrap();
        set_server_autostart(&db,"alpha",true).unwrap();
        delete(&db,"alpha").unwrap();
        assert!(autostart_servers(&db).unwrap().is_empty());
        let count:i64=db.query_row("SELECT COUNT(*) FROM server_launch_preferences WHERE server_id='alpha'",[],|r|r.get(0)).unwrap();
        assert_eq!(count,0);
    }
    #[test]
    fn archived_server_restore_requires_new_opt_in(){
        let db=init_db(Path::new(":memory:")).unwrap();
        let server=example("alpha","Alpha");
        insert(&db,&server).unwrap();
        set_server_autostart(&db,"alpha",true).unwrap();
        archive(&db,&server,Path::new("/tmp/mobs-auto-archive")).unwrap();
        assert!(autostart_servers(&db).unwrap().is_empty());
        restore_archived(&db,"alpha",&server).unwrap();
        assert!(!server_autostart(&db,"alpha").unwrap());
    }
}
