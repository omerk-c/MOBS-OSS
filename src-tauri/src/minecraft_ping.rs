//! Minecraft Java Edition Server List Ping (1.7+).
//! No status proxy: TCP talks directly to the selected Minecraft endpoint.
//! DNS SRV uses the operating system's configured resolver; explicit ports skip SRV.
use crate::playit::PublicStatus;
use hickory_resolver::{TokioResolver, proto::rr::{RData, RecordType}};
use serde_json::Value;
use std::{time::{Duration, Instant, SystemTime, UNIX_EPOCH}};
use tokio::{io::{AsyncReadExt, AsyncWriteExt}, net::TcpStream, time::timeout};

const MAX_PACKET: usize = 128 * 1024;
const QUERY_TIMEOUT: Duration = Duration::from_secs(9);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);

fn varint(mut n: u32) -> Vec<u8> {
    let mut result = Vec::with_capacity(5);
    loop {
        let mut b = (n & 0x7f) as u8;
        n >>= 7;
        if n > 0 { b |= 0x80; }
        result.push(b);
        if n == 0 { break; }
    }
    result
}
fn decode_varint(bytes: &[u8], offset: &mut usize) -> Result<u32, String> {
    let mut value = 0u32;
    for i in 0..5 {
        let byte = *bytes.get(*offset).ok_or("Truncated Minecraft VarInt")?;
        *offset += 1;
        if i == 4 && byte & 0xf0 != 0 { return Err("Invalid Minecraft VarInt".into()); }
        value |= ((byte & 0x7f) as u32) << (i * 7);
        if byte & 0x80 == 0 { return Ok(value); }
    }
    Err("Minecraft VarInt exceeds five bytes".into())
}
async fn read_varint(stream: &mut TcpStream) -> Result<usize, String> {
    let mut result = 0usize;
    for i in 0..5 {
        let b = stream.read_u8().await.map_err(|e|format!("Read Minecraft packet length: {e}"))?;
        if i == 4 && b & 0xf0 != 0 { return Err("Invalid packet length".into()); }
        result |= ((b & 0x7f) as usize) << (7*i);
        if b & 0x80 == 0 { return Ok(result); }
    }
    Err("Packet length exceeds five bytes".into())
}
fn packet(id: u32, payload: &[u8]) -> Vec<u8> {
    let body_len = varint(id).len() + payload.len();
    let mut result = varint(body_len as u32);
    result.extend(varint(id));
    result.extend(payload);
    result
}
fn handshake(host: &str, port: u16) -> Result<Vec<u8>, String> {
    if host.len() > 253 || host.is_empty() { return Err("Invalid server host".into()); }
    let mut body = varint(u32::MAX); // Protocol -1: status lookup, not a client login.
    body.extend(varint(host.len() as u32));
    body.extend_from_slice(host.as_bytes());
    body.extend(port.to_be_bytes());
    body.extend(varint(1)); // next state: status
    Ok(packet(0, &body))
}
fn text_component(v: &Value, output: &mut String, depth: usize) {
    if depth > 12 || output.len() >= 2048 {return;}
    match v {
        Value::String(s) => output.push_str(s),
        Value::Array(items) => for item in items.iter().take(30) {text_component(item, output, depth+1);},
        Value::Object(map) => {
            if let Some(s) = map.get("text").and_then(Value::as_str) { output.push_str(s); }
            if let Some(s) = map.get("translate").and_then(Value::as_str) { if output.is_empty(){output.push_str(s);} }
            if let Some(items) = map.get("extra").and_then(Value::as_array) {
                for item in items.iter().take(30){text_component(item, output, depth+1);}
            }
        },
        _ => {}
    }
}
fn clean_motd(raw: &str) -> String {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        if c == '§' { chars.next(); continue; }
        if out.len() >= 2048 { break; }
        if c == '\n' || (c >= ' ' && c != '\u{7f}') {out.push(c);}
    }
    out
}
fn response_json(frame: &[u8]) -> Result<Value, String> {
    let mut offset = 0;
    if decode_varint(frame, &mut offset)? != 0 {return Err("Not a Minecraft status response".into());}
    let len = decode_varint(frame, &mut offset)? as usize;
    if len > MAX_PACKET || len != frame.len().saturating_sub(offset) {return Err("Invalid Minecraft status JSON size".into());}
    let json: Value = serde_json::from_slice(&frame[offset..]).map_err(|_|"Invalid Minecraft status JSON".to_string())?;
    if !json.is_object() {return Err("Minecraft status JSON must be an object".into());}
    Ok(json)
}
fn icon(value: &Value) -> Option<String> {
    let s = value.get("favicon")?.as_str()?;
    const PREFIX: &str = "data:image/png;base64,";
    let payload = s.strip_prefix(PREFIX)?;
    if payload.len() < 100 || payload.len() > 24_000 || !payload.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=') {return None;}
    Some(s.to_string())
}
fn now_ms() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis().min(u128::from(u64::MAX)) as u64 }
fn blank(address: String, host: String, port: u16) -> PublicStatus {
    PublicStatus {source:"Minecraft Java TCP (direct)".into(), queried_address:address,
        online:false,host,port,icon_data_url:None,motd_lines:vec![],version_text:String::new(),
        players_online:None,players_max:None,protocol_version:None,software:String::new(),
        eula_blocked:None,srv_record:String::new(),plugin_summary:vec![],mod_summary:vec![],
        latency_ms:None,checked_at_ms:now_ms(),error_kind:None,error_message:None,player_sample:vec![]}
}
fn interpret(json: &Value, status: &mut PublicStatus, latency: u32) {
    status.online = true;
    status.latency_ms = Some(latency);
    status.version_text = json.pointer("/version/name").and_then(Value::as_str).unwrap_or("Unknown").chars().take(100).collect();
    status.protocol_version = json.pointer("/version/protocol").and_then(Value::as_i64);
    status.players_online = json.pointer("/players/online").and_then(Value::as_u64).and_then(|n|u32::try_from(n).ok());
    status.players_max = json.pointer("/players/max").and_then(Value::as_u64).and_then(|n|u32::try_from(n).ok());
    status.player_sample = json.pointer("/players/sample").and_then(Value::as_array).map(|items|items.iter().take(30)
        .filter_map(|v| v.get("name").and_then(Value::as_str))
        .filter(|s|!s.is_empty() && s.len()<=32).map(str::to_string).collect()).unwrap_or_default();
    status.icon_data_url = icon(json);
    if let Some(description) = json.get("description") {
        let mut raw=String::new();text_component(description,&mut raw,0);
        status.motd_lines=clean_motd(&raw).lines().take(8).map(str::to_string).collect();
    }
    // Vanilla Server List Ping does NOT expose an authoritative mod/plugin list,
    // software name, EULA state, or installed modpack. Never invent these.
}
fn error_kind(err: &str) -> &'static str {
    let lower = err.to_lowercase();
    if lower.contains("timed out") || lower.contains("timeout") {"timeout"}
    else if lower.contains("refused") {"refused"}
    else if lower.contains("lookup") || lower.contains("resolve") || lower.contains("dns") || lower.contains("not known") {"dns"}
    else if lower.contains("packet") || lower.contains("varint") || lower.contains("json") {"protocol"}
    else {"network"}
}
async fn resolve_srv(host: &str, original_port: u16, explicit_port: bool) -> (String, u16, Option<String>) {
    if explicit_port || host.parse::<std::net::IpAddr>().is_ok() || host == "localhost" {return (host.to_string(),original_port,None);}
    let Ok(resolver) = TokioResolver::builder_tokio().and_then(|builder| builder.build()) else {return (host.to_string(),original_port,None);};
    let query = format!("_minecraft._tcp.{host}.");
    let Ok(Ok(lookup))=timeout(Duration::from_secs(2),resolver.lookup(query, RecordType::SRV)).await else {return (host.to_string(),original_port,None);};
    let Some(record)=lookup.answers().iter().filter_map(|record| match &record.data { RData::SRV(srv) => Some(srv), _ => None }).filter(|r|r.port>0 && r.target.to_utf8()!=".")
        .min_by_key(|r|(r.priority, std::cmp::Reverse(r.weight))) else {return (host.to_string(),original_port,None);};
    let target = record.target.to_utf8().trim_end_matches('.').to_string();
    if target.is_empty() || target.len()>253 {return (host.to_string(),original_port,None);}
    let port = record.port;
    (target.clone(),port,Some(format!("{target}:{port}")))
}
async fn direct_request(host: &str, port: u16) -> Result<(Value,u32), String> {
    let start=Instant::now();
    let mut stream=timeout(CONNECT_TIMEOUT, TcpStream::connect((host,port))).await
        .map_err(|_|"Connection timed out".to_string())?
        .map_err(|e|format!("Connect to Minecraft server: {e}"))?;
    stream.write_all(&handshake(host,port)?).await.map_err(|e|e.to_string())?;
    stream.write_all(&packet(0,&[])).await.map_err(|e|e.to_string())?;
    let len=read_varint(&mut stream).await?;
    if len == 0 || len > MAX_PACKET {return Err("Minecraft packet size rejected".into());}
    let mut frame=vec![0u8;len];
    stream.read_exact(&mut frame).await.map_err(|e|format!("Read Minecraft response: {e}"))?;
    let status=response_json(&frame)?;
    // Send standard ping after status. Some implementations don't answer pong;
    // status RTT remains a valid fallback instead of reporting the server offline.
    let status_rtt=start.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;
    let ping=packet(1,&0i64.to_be_bytes());
    let latency=if stream.write_all(&ping).await.is_ok() {
        let ping_start=Instant::now();
        match timeout(Duration::from_millis(750),async {
            let length=read_varint(&mut stream).await?;
            if length != 9 {return Err("Unexpected pong size".to_string());}
            let mut pong=[0u8;9];stream.read_exact(&mut pong).await.map_err(|e|e.to_string())?;
            if pong[0]!=1 || pong[1..]!=0i64.to_be_bytes() {return Err("Invalid pong".into());}
            Ok::<(),String>(())
        }).await {Ok(Ok(()))=>ping_start.elapsed().as_millis().min(u128::from(u32::MAX)) as u32,_=>status_rtt}
    } else {status_rtt};
    Ok((status,latency))
}
/// Network failures return an offline snapshot with a bounded explanation;
/// validation and missing address errors remain command errors.
pub async fn query(address:String, host:String, port:u16, explicit_port:bool)->PublicStatus {
    let mut result=blank(address,host.clone(),port);
    let attempt=timeout(QUERY_TIMEOUT, async {
        let (resolved, resolved_port, srv)=resolve_srv(&host,port,explicit_port).await;
        result.host=resolved.clone();result.port=resolved_port;
        result.srv_record=srv.unwrap_or_default();
        direct_request(&resolved,resolved_port).await
    }).await;
    match attempt {
        Ok(Ok((json,latency)))=>interpret(&json,&mut result,latency),
        Ok(Err(err))=>{result.error_kind=Some(error_kind(&err).into());result.error_message=Some(err.chars().take(240).collect());},
        Err(_)=>{result.error_kind=Some("timeout".into());result.error_message=Some("Minecraft status query timed out after nine seconds".into());},
    }
    result
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn varint_and_handshake(){
        assert_eq!(varint(0),vec![0]);assert_eq!(varint(300),vec![0xac,0x02]);
        assert_eq!(varint(u32::MAX),vec![0xff,0xff,0xff,0xff,0x0f]);
        let bytes=handshake("mc.example.com",25565).unwrap();
        let mut p=0;let size=decode_varint(&bytes,&mut p).unwrap() as usize;
        assert_eq!(size,bytes.len()-p);assert_eq!(decode_varint(&bytes,&mut p).unwrap(),0);
        assert_eq!(&bytes[p..p+5],&[0xff,0xff,0xff,0xff,0x0f]);
    }
    #[test] fn status_json_is_bounded(){
        // Minecraft MOTD can contain UTF-8 (e.g. the formatting sign §).
        // A raw byte literal (br#"..."#) forbids non-ASCII characters in Rust.
        let v=r#"{"version":{"name":"1.21.8","protocol":772},"players":{"online":2,"max":20},"description":{"text":"Welcome","extra":[{"text":"§a!"}]}}"#.as_bytes();
        let mut data=varint(v.len() as u32);data.extend_from_slice(v);
        let mut frame=vec![0];frame.extend(data);
        let json=response_json(&frame).unwrap();let mut status=blank("localhost".into(),"localhost".into(),25565);
        interpret(&json,&mut status,42);
        assert_eq!(status.motd_lines,vec!["Welcome!"]);
        assert_eq!(status.players_online,Some(2));assert_eq!(status.latency_ms,Some(42));
        assert!(response_json(&vec![0,0x80,0x80,0x80,0x80,0x80]).is_err());
    }
    #[test] fn no_guessing_unavailable_fields(){
        let json:Value=serde_json::json!({"version":{"name":"Fabric"},"players":{"online":0,"max":10}});
        let mut status=blank("demo".into(),"demo".into(),25565);
        interpret(&json,&mut status,3);
        assert!(status.mod_summary.is_empty()&&status.plugin_summary.is_empty()&&status.eula_blocked.is_none());
    }
    #[test] fn errors_classified(){assert_eq!(error_kind("Connection refused"),"refused");assert_eq!(error_kind("Packet too big"),"protocol");}
}

#[cfg(test)] mod tcp_contract_tests {
    use super::*;
    use tokio::net::TcpListener;
    #[tokio::test]
    async fn real_local_tcp_status_and_pong() {
        let listener=TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port=listener.local_addr().unwrap().port();
        let responder=tokio::spawn(async move {
            let (mut stream, _)=listener.accept().await.unwrap();
            let len=read_varint(&mut stream).await.unwrap();
            let mut hs=vec![0u8;len];stream.read_exact(&mut hs).await.unwrap();
            let mut cursor=0;
            assert_eq!(decode_varint(&hs,&mut cursor).unwrap(),0); // handshake
            let len=read_varint(&mut stream).await.unwrap();
            let mut status=vec![0u8;len];stream.read_exact(&mut status).await.unwrap();
            assert_eq!(status,vec![0]); // request, no payload
            let json=br#"{"version":{"name":"1.21.8","protocol":772},"players":{"online":3,"max":20},"description":{"text":"Test server"}}"#;
            let mut payload=varint(json.len() as u32);payload.extend_from_slice(json);
            stream.write_all(&packet(0,&payload)).await.unwrap();
            let len=read_varint(&mut stream).await.unwrap();
            let mut ping=vec![0u8;len];stream.read_exact(&mut ping).await.unwrap();
            assert_eq!(ping.as_slice(),&packet(1,&0i64.to_be_bytes())[1..]);
            stream.write_all(&packet(1,&0i64.to_be_bytes())).await.unwrap();
        });
        let (json,_latency)=direct_request("127.0.0.1",port).await.unwrap();
        assert_eq!(json.pointer("/players/online").and_then(Value::as_u64),Some(3));
        responder.await.unwrap();
    }
}
