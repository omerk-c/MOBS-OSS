//! Safely view/edit Velocity's backend routing without touching secrets or
//! inventing a config that conflicts with the upstream Velocity release.
//! The proxy creates velocity.toml and forwarding.secret on first startup.
use crate::{AppState, model::Server};
use serde::{Serialize, Deserialize};
use sha2::{Digest, Sha256};
use std::{collections::HashSet, fs, io::Write, path::Path};
use tauri::{AppHandle, Manager, State};
use toml_edit::{DocumentMut, Item, Array, value};
use uuid::Uuid;

const MAX_CONFIG_BYTES: u64 = 1024 * 1024;
const MAX_BACKENDS: usize = 32;

#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct VelocityBackend {pub name:String,pub address:String}
#[derive(Debug,Clone,Serialize)]
pub struct VelocityConfig {
    pub server_id:String,
    pub initialized:bool,
    pub fingerprint:String,
    pub bind:String,
    pub forwarding_mode:String,
    pub backends:Vec<VelocityBackend>,
    pub try_order:Vec<String>,
}
fn backend_name(name:&str)->bool{
    !name.is_empty() && name.len()<=24 && name!="try" &&
    name.bytes().all(|c|c.is_ascii_lowercase()||c.is_ascii_digit()||c==b'_'||c==b'-')
}
fn backend_address(address:&str)->bool{
    if address.len()>255 || address.is_empty(){return false;}
    let Some((host,port))=address.rsplit_once(':') else {return false};
    // Restrict to normal IPv4/DNS addresses. IPv6 addresses can be configured
    // through the file manager if needed; no shell or network access here.
    if host.len()>240 || host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains("..") ||
       !host.bytes().all(|b|b.is_ascii_alphanumeric()||b==b'.'||b==b'-') {return false;}
    port.parse::<u16>().is_ok_and(|p|p!=0)
}
fn validate(backends:&[VelocityBackend],order:&[String])->Result<(),String>{
    if backends.is_empty() || backends.len()>MAX_BACKENDS{return Err("Configure 1-32 backend servers before saving".into());}
    let mut names=HashSet::new();
    let mut addresses=HashSet::new();
    for backend in backends {
        if !backend_name(&backend.name){return Err(format!("Invalid backend name: {}",backend.name));}
        if !backend_address(&backend.address){return Err(format!("Invalid backend address for {} (use hostname:port)",backend.name));}
        if !names.insert(backend.name.as_str()) {return Err("Duplicate backend name".into());}
        if !addresses.insert(backend.address.as_str()) {return Err("Duplicate backend address".into());}
    }
    if order.is_empty()||order.len()>MAX_BACKENDS{return Err("Select at least one default backend".into());}
    let mut seen=HashSet::new();
    for name in order {
        if !names.contains(name.as_str()) || !seen.insert(name.as_str()) {
            return Err("Default routing list must contain each selected backend at most once".into());
        }
    }
    Ok(())
}
fn fingerprint(data:&str)->String{format!("{:x}",Sha256::digest(data.as_bytes()))}
fn config_path(server:&Server)->Result<std::path::PathBuf,String>{
    if server.loader!="velocity"{return Err("Selected instance is not a Velocity proxy".into());}
    let root=Path::new(&server.folder);
    if root.is_symlink()||!root.is_dir(){return Err("Velocity directory is missing or symbolic link".into());}
    let config=root.join("velocity.toml");
    if config.is_symlink(){return Err("Velocity configuration may not be a symbolic link".into());}
    Ok(config)
}
fn load(server:&Server)->Result<VelocityConfig,String>{
    let file=config_path(server)?;
    if !file.exists(){return Ok(VelocityConfig{
        server_id:server.id.clone(),initialized:false,fingerprint:String::new(),bind:String::new(),
        forwarding_mode:String::new(),backends:vec![],try_order:vec![],
    });}
    let size=fs::metadata(&file).map_err(|e|e.to_string())?.len();
    if size>MAX_CONFIG_BYTES{return Err("Velocity configuration exceeds 1 MiB".into());}
    let contents=fs::read_to_string(&file).map_err(|e|e.to_string())?;
    if contents.len() as u64>MAX_CONFIG_BYTES{return Err("Velocity configuration exceeds 1 MiB".into());}
    let doc=contents.parse::<DocumentMut>().map_err(|e|format!("Invalid Velocity TOML configuration: {e}"))?;
    let mut backends=Vec::new();let mut order=Vec::new();
    if let Some(servers)=doc.get("servers").and_then(Item::as_table){
        for (key,item) in servers.iter(){
            if key=="try" {
                order=item.as_array().map(|a|a.iter().filter_map(|v|v.as_str().map(str::to_owned)).collect()).unwrap_or_default();
            }else if let Some(address)=item.as_str(){
                backends.push(VelocityBackend{name:key.into(),address:address.into()});
            }
        }
    }
    Ok(VelocityConfig{server_id:server.id.clone(),initialized:true,
        fingerprint:fingerprint(&contents),
        bind:doc.get("bind").and_then(Item::as_str).unwrap_or("").into(),
        forwarding_mode:doc.get("player-info-forwarding-mode").and_then(Item::as_str).unwrap_or("").into(),
        backends,try_order:order})
}

/// Pure TOML rewrite so preservation of unrelated options can be unit-tested.
/// Never touch player-info-forwarding-mode, online-mode or forwarding.secret.
fn rewrite_backends(original:&str,backends:&[VelocityBackend],order:&[String])->Result<String,String>{
    validate(backends,order)?;
    let mut doc=original.parse::<DocumentMut>().map_err(|e|format!("Invalid Velocity TOML: {e}"))?;
    let section=doc.get_mut("servers").and_then(Item::as_table_mut)
        .ok_or("Velocity configuration has no [servers] section")?;
    let old:Vec<String>=section.iter().map(|(name,_)|name.to_owned()).collect();
    for name in old {if name!="try"{section.remove(&name);}}
    for backend in backends {section[backend.name.as_str()]=value(backend.address.as_str());}
    let mut array=Array::new();for name in order{array.push(name.as_str());}
    section["try"]=value(array);
    let updated=doc.to_string();
    if updated.len() as u64>MAX_CONFIG_BYTES{return Err("Updated Velocity config is too large".into());}
    Ok(updated)
}
#[tauri::command]
pub fn get_velocity_config(state:State<'_,AppState>,server_id:String)->Result<VelocityConfig,String>{
    let server=crate::storage::get(&*state.db.lock().map_err(|_|"Database busy".to_string())?,&server_id)?;
    load(&server)
}
#[tauri::command]
pub fn save_velocity_backends(app:AppHandle,server_id:String,
    backends:Vec<VelocityBackend>,try_order:Vec<String>,expected_fingerprint:String)->Result<VelocityConfig,String>{
    validate(&backends,&try_order)?;
    let state=app.state::<AppState>();
    let _guard=state.backup_lock.try_lock().map_err(|_|"File operation already in progress".to_string())?;
    let server=crate::storage::get(&*state.db.lock().map_err(|_|"Database busy".to_string())?,&server_id)?;
    // Holding process mutex while checking status prevents a concurrent start.
    let mut processes=state.processes.lock().map_err(|_|"Process lock busy".to_string())?;
    if let Some(child)=processes.get_mut(&server_id){
        if child.try_wait().map_err(|e|e.to_string())?.is_none(){return Err("Stop the proxy before editing backends".into());}
    }
    let file=config_path(&server)?;
    if !file.is_file(){return Err("Start and stop Velocity once to generate velocity.toml before editing".into());}
    let original=fs::read_to_string(&file).map_err(|e|e.to_string())?;
    if original.len() as u64>MAX_CONFIG_BYTES{return Err("Velocity configuration exceeds 1 MiB".into());}
    if fingerprint(&original)!=expected_fingerprint{return Err("Velocity configuration changed on disk. Refresh before saving".into());}
    // Preserve all unrelated configuration and authentication fields.
    let updated=rewrite_backends(&original,&backends,&try_order)?;
    let temporary=file.with_file_name(format!(".mobs-velocity-{}.tmp",Uuid::new_v4()));
    let save= (||->Result<(),String>{
        let mut stream=fs::OpenOptions::new().create_new(true).write(true).open(&temporary).map_err(|e|e.to_string())?;
        stream.write_all(updated.as_bytes()).map_err(|e|e.to_string())?;
        stream.sync_all().map_err(|e|e.to_string())?;
        drop(stream);
        #[cfg(windows)] {
            // Windows cannot replace an existing file with rename. Preserve an
            // accessible recovery copy if the replacement fails.
            let backup=file.with_file_name(format!("velocity-{}.backup.toml",Uuid::new_v4()));
            fs::rename(&file,&backup).map_err(|e|e.to_string())?;
            if let Err(e)=fs::rename(&temporary,&file){let _=fs::rename(&backup,&file);return Err(e.to_string());}
        }
        #[cfg(not(windows))] fs::rename(&temporary,&file).map_err(|e|e.to_string())?;
        Ok(())
    })();
    if save.is_err(){let _=fs::remove_file(&temporary);}
    save?;
    drop(processes);
    load(&server)
}
#[cfg(test)] mod tests{
    use super::*;
    #[test] fn rejects_unsafe_names_and_addresses(){
        for name in ["","try","bad name","../path","Lobby"]{assert!(!backend_name(name));}
        for addr in ["","127.0.0.1","127.0.0.1:0","127.0.0.1:65536","http://example.com:25565","my..server:25565"]{assert!(!backend_address(addr));}
        assert!(backend_address("127.0.0.1:25566"));
    }
    #[test] fn preserving_other_toml_options(){
        let original=r#"bind = "0.0.0.0:25577"
online-mode = true
player-info-forwarding-mode = "modern"
forwarding-secret-file = "forwarding.secret"
[servers]
lobby = "127.0.0.1:25566"
try = ["lobby"]
[advanced]
compression-level = 6
"#;
        let backends=vec![VelocityBackend{name:"survival".into(),address:"127.0.0.1:25567".into()}];
        let result=rewrite_backends(original,&backends,&["survival".into()]).unwrap();
        let doc=result.parse::<DocumentMut>().unwrap();
        assert_eq!(doc["online-mode"].as_bool(),Some(true));
        assert_eq!(doc["player-info-forwarding-mode"].as_str(),Some("modern"));
        assert_eq!(doc["forwarding-secret-file"].as_str(),Some("forwarding.secret"));
        assert_eq!(doc["advanced"]["compression-level"].as_integer(),Some(6));
        assert_eq!(doc["servers"]["survival"].as_str(),Some("127.0.0.1:25567"));
        assert!(doc["servers"].as_table().unwrap().get("lobby").is_none());
        assert_eq!(doc["servers"]["try"].as_array().unwrap().get(0).and_then(|v|v.as_str()),Some("survival"));
    }
    #[test] fn empty_toml_server_section_fails(){
        let b=vec![VelocityBackend{name:"lobby".into(),address:"127.0.0.1:25566".into()}];
        assert!(rewrite_backends("bind='localhost:25577'",&b,&["lobby".into()]).is_err());
    }
    #[test] fn rejects_empty_and_duplicate_routes(){
        let b=vec![VelocityBackend{name:"lobby".into(),address:"127.0.0.1:25566".into()}];
        assert!(validate(&b,&[]).is_err());
        assert!(validate(&b,&["unknown".into()]).is_err());
        assert!(validate(&b,&["lobby".into(),"lobby".into()]).is_err());
        assert!(validate(&b,&["lobby".into()]).is_ok());
    }
}
