use crate::{model::{JavaRuntime, Server}, versions};
use reqwest::Client;
use serde::Serialize;
use std::path::Path;
use regex::Regex;
use std::{collections::HashSet, env, path::PathBuf, process::Command};

pub fn parse_major(raw:&str)->Option<(u32,String)> {
    let r=Regex::new(r#"version\s+"?((?:1\.)?\d+)(?:[.\d+_+-]*)"?"#).ok()?;
    let cap=r.captures(raw)?;
    let version=cap.get(1)?.as_str().to_string();
    let major= if version.starts_with("1.") {version[2..].parse().ok()?} else {version.parse().ok()?};
    Some((major,raw.lines().next().unwrap_or("").trim().to_string()))
}
pub fn probe(path:&str)->Result<JavaRuntime,String> {
    let output=Command::new(path).arg("-version").output().map_err(|e|format!("Java çalıştırılamadı ({path}): {e}"))?;
    let raw=format!("{}{}",String::from_utf8_lossy(&output.stderr),String::from_utf8_lossy(&output.stdout));
    let (major,version)=parse_major(&raw).ok_or_else(||format!("Java sürümü okunamadı: {raw}"))?;
    if !output.status.success(){return Err(format!("Java sürüm sorgusu başarısız: {raw}"));}
    Ok(JavaRuntime{path:path.into(),major,version})
}

#[derive(Debug, Clone, Serialize)]
pub struct JavaCompatibility {
    pub server_id:String,
    pub game_version:String,
    pub java_path:String,
    pub required_major:Option<u32>,
    pub found_major:Option<u32>,
    pub detected_version:Option<String>,
    pub source:String,
    pub status:String,
    pub detail:String,
}

/// Only local settings and absolute PATH entries can select Java for an
/// external restore. Never resolve a relative executable in the restored tree.
pub(crate) fn restore_preference(preference:&str)->String {
    let preferred=preference.trim();
    let binary=if cfg!(windows) {"java.exe"} else {"java"};
    let candidate=Path::new(preferred);
    let usable=|path:&Path| {
        let Ok(meta)=path.metadata() else {return false;};
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o111 == 0 {return false;}
        }
        meta.is_file()
    };
    let selected=if preferred=="java" || (cfg!(windows) && preferred.eq_ignore_ascii_case(binary)) {
        env::var_os("PATH").and_then(|paths| env::split_paths(&paths)
            .filter(|p|p.is_absolute()).map(|p|p.join(binary)).find(|p|usable(p)))
    } else if candidate.is_absolute() &&
        candidate.file_name().and_then(|n|n.to_str()).is_some_and(|n|n.eq_ignore_ascii_case(binary)) &&
        usable(candidate) {
        Some(candidate.to_owned())
    } else { None };
    selected.and_then(|p|p.into_os_string().into_string().ok()).unwrap_or_default()
}

pub async fn check_server(client:&Client,data_dir:&Path,server:&Server)->JavaCompatibility {
    check_server_with_probe(client,data_dir,server,probe).await
}

pub(crate) async fn check_server_with_probe(
    client:&Client,data_dir:&Path,server:&Server,
    probe_java:impl FnOnce(&str)->Result<JavaRuntime,String>,
)->JavaCompatibility {
    // A pending choice must not cause network access or a process spawn,
    // including when server_autostart calls start_server before UI startup.
    if server.java_path.trim().is_empty() {
        return JavaCompatibility{server_id:server.id.clone(),game_version:server.game_version.clone(),
            java_path:String::new(),required_major:None,found_major:None,detected_version:None,
            source:"unknown".into(),status:"missing".into(),detail:"Select a local Java runtime.".into()};
    }
    let requirement=if server.loader=="velocity"{
        crate::server_software::velocity_java_requirement(&server.game_version)
            .map(|major|versions::JavaRequirement{game_version:server.game_version.clone(),major,source:"velocity".into()})
            .ok_or_else(||"Unsupported Velocity runtime release".to_string())
    }else{versions::java_requirement(client,data_dir,&server.game_version).await};
    let discovered=probe_java(&server.java_path);
    let (required_major,source,requirement_error)=match requirement {
        Ok(v)=>(Some(v.major),v.source,String::new()),
        Err(error)=>(None,"unknown".into(),error),
    };
    let (found_major,detected_version,probe_error)=match discovered {
        Ok(java)=>(Some(java.major),Some(java.version),String::new()),
        Err(error)=>(None,None,error),
    };
    let (status,detail)=if found_major.is_none(){("missing",probe_error)}
        else if required_major.is_none(){("unknown",requirement_error)}
        else if found_major.unwrap_or(0)<required_major.unwrap_or(0){
            ("too_old",format!("{} {} requires Java {} or newer; configured Java is {}",if server.loader=="velocity"{"Velocity"}else{"Minecraft"},server.game_version,required_major.unwrap_or(0),found_major.unwrap_or(0)))
        }else{("compatible",String::new())};
    JavaCompatibility{server_id:server.id.clone(),game_version:server.game_version.clone(),java_path:server.java_path.clone(),
        required_major,found_major,detected_version,source,status:status.into(),detail}
}
pub fn discover()->Vec<JavaRuntime> {
    let mut paths=vec![PathBuf::from("java")];
    let binary=if cfg!(windows){"java.exe"} else {"java"};
    if let Some(home)=env::var_os("JAVA_HOME"){paths.push(PathBuf::from(home).join("bin").join(binary));}
    if let Some(path)=env::var_os("PATH") {for p in env::split_paths(&path) {paths.push(p.join(binary));}}
    #[cfg(target_os="linux")]
    if let Ok(entries)=std::fs::read_dir("/usr/lib/jvm") {for entry in entries.flatten(){paths.push(entry.path().join("bin/java"));}}
    #[cfg(windows)]
    for var in ["ProgramFiles","ProgramFiles(x86)"] {if let Some(base)=env::var_os(var){for name in ["Java","Eclipse Adoptium","Microsoft"] {if let Ok(versions)=std::fs::read_dir(PathBuf::from(&base).join(name)){for item in versions.flatten(){paths.push(item.path().join("bin/java.exe"));}}}}}
    let mut seen=HashSet::new();
    paths.into_iter().filter(|p|seen.insert(p.to_string_lossy().to_string())).filter_map(|p|probe(p.to_str()?).ok()).collect()
}
#[cfg(test)] mod tests {
 use super::*;
 #[test]
 fn restored_runtime_never_falls_back_to_relative_paths() {
     for preference in ["", "  ", "./java", "bin/java", "bin\\java.exe", "../java"] {
         assert!(restore_preference(preference).is_empty());
     }
     let missing=std::env::temp_dir().join(uuid::Uuid::new_v4().to_string())
         .join(if cfg!(windows){"java.exe"}else{"java"});
     assert!(restore_preference(missing.to_str().unwrap()).is_empty());
 }
 #[test] fn handles_legacy_and_modern_java(){assert_eq!(parse_major("java version \"1.8.0_412\"").unwrap().0,8);assert_eq!(parse_major("openjdk version \"21.0.6\" 2025").unwrap().0,21);assert_eq!(parse_major("openjdk version \"25-ea\"").unwrap().0,25);}
}
