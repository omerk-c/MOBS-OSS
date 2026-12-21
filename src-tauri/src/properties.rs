use crate::{storage,AppState};
use serde::{Deserialize,Serialize};
use std::{collections::BTreeMap,fs,path::Path};
use tauri::State;

#[derive(Serialize,Deserialize)] pub struct Properties {pub values:BTreeMap<String,String>}
fn parse(text:&str)->BTreeMap<String,String>{
    let mut result=BTreeMap::new();
    for line in text.lines(){let s=line.trim();if s.starts_with('#')||s.starts_with('!')||s.is_empty(){continue;}
        if let Some((k,v))=s.split_once('='){result.insert(k.trim().to_string(),v.trim().to_string());}
    }
    result
}
fn validate(key:&str,value:&str)->Result<(),String>{
    if value.chars().any(|c|c=='\r'||c=='\n'||c=='\0') || value.len()>500 {return Err(format!("{key}: geçersiz karakter veya uzunluk"));}
    match key {
        "server-port"=>{let n:u16=value.parse().map_err(|_|"Port 1–65535 arası olmalı")?;if n==0{return Err("Port sıfır olamaz".into());}},
        "max-players"=>{let n:u32=value.parse().map_err(|_|"Oyuncu sayısı sayı olmalı")?;if !(1..=1000).contains(&n){return Err("Oyuncu sayısı 1–1000 olmalı".into());}},
        "view-distance"|"simulation-distance"=>{let n:u8=value.parse().map_err(|_|"Görüş mesafesi sayı olmalı")?;if !(2..=32).contains(&n){return Err("Mesafe 2–32 olmalı".into());}},
        "online-mode"|"pvp"|"white-list"=>{if value!="true"&&value!="false"{return Err(format!("{key}: true/false olmalı"));}},
        "difficulty"=>{if !["peaceful","easy","normal","hard"].contains(&value){return Err("Geçersiz zorluk".into());}},
        "gamemode"=>{if !["survival","creative","adventure","spectator"].contains(&value){return Err("Geçersiz oyun modu".into());}},
        "motd"=>{},
        _=>return Err(format!("Bu anahtar görsel düzenleyicide desteklenmiyor: {key}")),
    }
    Ok(())
}
fn patch(old:&str,changes:&BTreeMap<String,String>)->String{
    let mut seen=std::collections::HashSet::<String>::new();
    let mut out=Vec::new();
    for line in old.lines(){
        if let Some((k,_))=line.split_once('='){
            let key=k.trim();if !key.starts_with('#') {if let Some(new)=changes.get(key){out.push(format!("{key}={new}"));seen.insert(key.to_string());continue;}}
        }
        out.push(line.to_string());
    }
    for (key,val) in changes {if !seen.contains(key){out.push(format!("{key}={val}"));}}
    format!("{}\n",out.join("\n"))
}
fn path_for(state:&AppState,id:&str)->Result<std::path::PathBuf,String>{
    let server=storage::get(&*state.db.lock().map_err(|_|"Veritabanı meşgul".to_string())?,id)?;
    Ok(Path::new(&server.folder).join("server.properties"))
}
#[tauri::command]
pub fn read_properties(state:State<'_,AppState>,id:String)->Result<Properties,String>{
    let path=path_for(&state,&id)?;
    let data=if path.exists(){fs::read_to_string(&path).map_err(|e|e.to_string())?}else{String::new()};
    let mut values=parse(&data);
    for (k,v) in [("server-port","25565"),("max-players","20"),("motd","A Minecraft Server"),("difficulty","easy"),("gamemode","survival"),("view-distance","10"),("simulation-distance","10"),("pvp","true"),("white-list","false"),("online-mode","true")] {values.entry(k.to_string()).or_insert(v.to_string());}
    Ok(Properties{values})
}
#[tauri::command]
pub fn write_properties(state:State<'_,AppState>,id:String,changes:BTreeMap<String,String>,confirm_offline:bool)->Result<(),String>{
    let _file_guard=state.backup_lock.try_lock().map_err(|_|"File operations busy".to_string())?;
    let path=path_for(&state,&id)?;
    let old=match fs::read_to_string(&path){
        Ok(data)=>data,
        Err(e) if e.kind()==std::io::ErrorKind::NotFound=>String::new(),
        Err(e)=>return Err(format!("Cannot read existing server.properties: {e}")),
    };
    // Identity verification must remain on in the current release.
    let _ = confirm_offline;
    if changes.get("online-mode").map(String::as_str)==Some("false") {
        return Err("Bu sürümde resmi kimlik doğrulaması kapatılamaz".into());
    }
    for (k,v) in &changes {validate(k,v)?;}
    // Use a unique temporary filename and keep the original file as a real backup.
    // Moving the original first also works on Windows, where rename does not replace
    // an existing destination like it does on many Unix filesystems.
    let temp=path.with_extension(format!("properties.mobs-tmp-{}",uuid::Uuid::new_v4()));
    fs::write(&temp,patch(&old,&changes)).map_err(|e|format!("Cannot stage settings: {e}"))?;
    if path.exists(){
        let backup=path.with_extension(format!("properties.bak-{}",uuid::Uuid::new_v4()));
        if let Err(e)=fs::rename(&path,&backup){
            let _=fs::remove_file(&temp);
            return Err(format!("Cannot back up server.properties: {e}"));
        }
        if let Err(e)=fs::rename(&temp,&path){
            let rollback=fs::rename(&backup,&path);
            let _=fs::remove_file(&temp);
            return Err(match rollback{Ok(())=>format!("Save failed; original restored: {e}"),
                Err(e2)=>format!("Save failed: {e}; backup could not be restored: {e2}")});
        }
        Ok(())
    }else{
        fs::rename(&temp,&path).map_err(|e|{
            let _=fs::remove_file(&temp);
            format!("Cannot save settings: {e}")
        })
    }
}
#[cfg(test)] mod tests {
 use super::*;
 #[test] fn comments_and_unknown_keys_survive(){let mut c=BTreeMap::new();c.insert("max-players".into(),"32".into());let p=patch("# hello\ncustom=ok\nmax-players=20\n",&c);assert!(p.contains("# hello"));assert!(p.contains("custom=ok"));assert!(p.contains("max-players=32"));}
 #[test] fn invalid_ports_rejected(){assert!(validate("server-port","65536").is_err());assert!(validate("server-port","25565").is_ok());assert!(validate("online-mode","maybe").is_err());}
}
