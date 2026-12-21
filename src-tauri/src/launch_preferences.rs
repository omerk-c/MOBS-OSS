//! Per-server extra Java / Minecraft arguments. Nothing here invokes a shell.
//! Quoted values are grouped, while backslashes in ordinary paths are preserved
//! on both Linux and Windows. MOBS always owns the Java executable, heap flags,
//! server JAR/argfile and working directory.
use crate::{storage,AppState};
use serde::{Deserialize,Serialize};
use tauri::State;

const MAX_FIELD_BYTES:usize=4096;
const MAX_ARG_COUNT:usize=64;

#[derive(Debug,Clone,Default,Serialize,Deserialize,PartialEq,Eq)]
pub struct ServerLaunchArguments {
    pub server_id:String,
    pub jvm_args:String,
    pub server_args:String,
}

/// Tokenize shell-like quoting without ever invoking a shell. A backslash
/// escapes whitespace or a quote outside quotes, and escapes a double quote
/// inside double quotes. Ordinary Windows paths (including UNC) stay intact.
pub fn tokenize(input:&str)->Result<Vec<String>,String>{
    if input.len()>MAX_FIELD_BYTES{return Err("Startup argument field exceeds 4096 bytes".into());}
    if input.chars().any(|c|c=='\0'||(c.is_control()&&!c.is_whitespace())) {
        return Err("Startup arguments contain invalid control characters".into());
    }
    let mut result=Vec::new();
    let mut current=String::new();
    let mut active=false;
    let mut quote:Option<char>=None;
    let mut iter=input.chars().peekable();
    while let Some(c)=iter.next(){
        match (quote,c) {
            (None,ch) if ch.is_whitespace()=>{
                if active {
                    if current.is_empty(){return Err("Startup arguments cannot contain an empty token".into());}
                    result.push(std::mem::take(&mut current));active=false;
                    if result.len()>MAX_ARG_COUNT{return Err("Too many startup arguments (max 64)".into());}
                }
            },
            (None,'\''|'"')=>{quote=Some(c);active=true;},
            (None,'\\')=>{
                if let Some(&next)=iter.peek(){
                    if next.is_whitespace() || next=='"' || next=='\'' {
                        current.push(iter.next().expect("peeked"));
                    }else{current.push('\\');}
                }else{current.push('\\');}
                active=true;
            },
            (None,ch)=>{current.push(ch);active=true;},
            (Some(q),ch) if ch==q=>{quote=None;},
            (Some('"'),'\\')=>{
                if let Some(&next)=iter.peek(){
                    if next=='"' {current.push(iter.next().expect("peeked"));}
                    else{current.push('\\');}
                }else{current.push('\\');}
            },
            (Some(_),ch)=>{current.push(ch);},
        }
    }
    if quote.is_some(){return Err("Unclosed quote in startup arguments".into());}
    if active {
        if current.is_empty(){return Err("Startup arguments cannot contain an empty token".into());}
        result.push(current);
    }
    if result.len()>MAX_ARG_COUNT{return Err("Too many startup arguments (max 64)".into());}
    Ok(result)
}

pub fn validated_tokens(jvm:&str,server:&str)->Result<(Vec<String>,Vec<String>),String>{
    let jvm_tokens=tokenize(jvm)?;
    let server_tokens=tokenize(server)?;
    for token in &jvm_tokens {
        let lower=token.to_ascii_lowercase();
        if !token.starts_with('-') || token=="-" {
            return Err(format!("JVM arguments must be Java flags: {token}"));
        }
        // The executable, classpath, main entrypoint and heap are controlled
        // by MOBS, not by user-supplied extra options.
        if lower.starts_with("-xmx")||lower.starts_with("-xms")
            || lower=="-jar"||lower=="-cp"||lower=="-classpath"||lower=="--class-path"
            || lower.starts_with("--class-path=")||lower=="-m"||lower=="--module"
            || lower.starts_with("--module=")||lower=="-version"||lower=="--version"
            || lower=="-help"||lower=="--help"||lower=="-showversion"
        {
            return Err(format!("JVM option is managed by MOBS or is not a startup flag: {token}"));
        }
    }
    Ok((jvm_tokens,server_tokens))
}

#[tauri::command]
pub fn get_server_launch_arguments(state:State<'_,AppState>,server_id:String)->Result<ServerLaunchArguments,String>{
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    storage::server_launch_arguments(&db,&server_id)
}

#[tauri::command]
pub fn set_server_launch_arguments(state:State<'_,AppState>,server_id:String,jvm_args:String,server_args:String)->Result<ServerLaunchArguments,String>{
    validated_tokens(&jvm_args,&server_args)?;
    // Use the same exclusive file/process guard as server start/delete so the
    // preferences cannot change between launch preflight and process spawn.
    let _guard=state.backup_lock.try_lock().map_err(|_|"File operations busy".to_string())?;
    let processes=state.processes.lock().map_err(|_|"Process lock busy".to_string())?;
    if processes.contains_key(&server_id){return Err("Stop the server before changing startup arguments".into());}
    let db=state.db.lock().map_err(|_|"Database busy".to_string())?;
    storage::set_server_launch_arguments(&db,&server_id,&jvm_args,&server_args)?;
    Ok(ServerLaunchArguments{server_id,jvm_args,server_args})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_quoted_flags_and_windows_paths(){
        assert_eq!(tokenize(r#"-XX:+UseG1GC -Dname="two words" '-Dquoted=hello world' -Dpath=C:\Java\bin"#).unwrap(),
            vec!["-XX:+UseG1GC","-Dname=two words","-Dquoted=hello world",r"-Dpath=C:\Java\bin"]);
    }
    #[test]
    fn preserves_unc_paths_and_escaped_spaces(){
        assert_eq!(tokenize(r#"-Dnetwork=\\host\share -Dfolder=hello\ world"#).unwrap(),
            vec![r"-Dnetwork=\\host\share","-Dfolder=hello world"]);
    }
    #[test]
    fn no_shell_expansion_and_errors_on_unmatched_quotes(){
        assert_eq!(tokenize("-Dliteral=$(touch /tmp/demo)").unwrap(),vec!["-Dliteral=$(touch","/tmp/demo)"]);
        assert!(tokenize("-Dfoo='unfinished").is_err());
        assert!(tokenize("-Dfoo=\0").is_err());
        assert!(tokenize("-Dfoo=\u{7}").is_err());
    }
    #[test]
    fn rejects_conflicting_java_entrypoint_and_memory_flags(){
        for bad in ["-Xmx8G","-Xms1024M","-jar attacker.jar","-cp .", "--module=xyz","hello"] {
            assert!(validated_tokens(bad,"").is_err(),"accepted {bad}");
        }
        assert!(validated_tokens("-XX:+UseG1GC -Dfile.encoding=UTF-8","--port 25566").is_ok());
    }
    #[test]
    fn empty_settings_are_backwards_compatible(){
        assert_eq!(validated_tokens("","").unwrap(),(Vec::<String>::new(),Vec::<String>::new()));
    }
}
