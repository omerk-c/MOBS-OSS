use crate::model::{GameVersion, GameVersions, LoaderVersion};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
use regex::Regex;

const MOJANG: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const FORGE: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
const NEOFORGE: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml";
const QUILT: &str = "https://meta.quiltmc.org/v3/versions";

pub fn client() -> Result<Client,String> {
    Client::builder().timeout(std::time::Duration::from_secs(25)).user_agent(concat!("MOBS/",env!("CARGO_PKG_VERSION")," (https://github.com/omerk-c/MOBS-OSS)"))
        .redirect(reqwest::redirect::Policy::limited(4)).build().map_err(|e| e.to_string())
}
pub(crate) fn approved_artifact_url<T: AsRef<str>>(url: &url::Url, hosts: &[T]) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.host_str().is_some_and(|host| hosts.iter().any(|entry| entry.as_ref() == host))
}

pub(crate) fn artifact_client(hosts: &[&str], timeout: std::time::Duration) -> Result<Client, String> {
    let hosts: Vec<String> = hosts.iter().map(|host| host.to_string()).collect();
    Client::builder()
        .timeout(timeout)
        .user_agent(concat!("MOBS/", env!("CARGO_PKG_VERSION")))
        .redirect(reqwest::redirect::Policy::custom(move |attempt| {
            if attempt.previous().len() >= 4 || !approved_artifact_url(attempt.url(), &hosts) {
                attempt.error("Unapproved artifact redirect")
            } else {
                attempt.follow()
            }
        }))
        .build()
        .map_err(|_| "Could not initialize artifact downloads".into())
}

#[cfg(test)]
mod artifact_url_tests {
    use super::approved_artifact_url;
    #[test]
    fn only_approved_https_artifact_urls_are_accepted() {
        let hosts = ["downloads.example"];
        assert!(approved_artifact_url(&url::Url::parse("https://downloads.example/test.jar").unwrap(), &hosts));
        for raw in ["http://downloads.example/test.jar", "https://other.example/test.jar", "https://downloads.example:444/test.jar"] {
            assert!(!approved_artifact_url(&url::Url::parse(raw).unwrap(), &hosts));
        }
    }
}
async fn cached_get(client: &Client, url: &str, cache: &Path) -> Result<(String,bool),String> {
    match client.get(url).send().await {
        Ok(r) if r.status().is_success() => {
            let text = r.text().await.map_err(|e| e.to_string())?;
            if let Some(parent) = cache.parent() {let _=fs::create_dir_all(parent);}
            let _=fs::write(cache, &text);
            Ok((text,false))
        }
        Ok(r) => fs::read_to_string(cache).map(|s|(s,true)).map_err(|_|format!("Servis yanıtı: {}",r.status())),
        Err(e) => fs::read_to_string(cache).map(|s|(s,true)).map_err(|_|format!("Bağlantı kurulamadı: {e}")),
    }
}
#[derive(Deserialize)] struct MojangManifest { versions: Vec<GameVersion> }
pub async fn game_versions(client: &Client, data_dir: &Path) -> Result<GameVersions,String> {
    let (text,cached) = cached_get(client,MOJANG,&data_dir.join("cache/mojang.json")).await?;
    let parsed: MojangManifest=serde_json::from_str(&text).map_err(|e| format!("Mojang sürüm verisi bozuk: {e}"))?;
    let mut snapshots=0usize;
    let versions=parsed.versions.into_iter().filter(|v| {
        if v.kind=="release" {true}
        else if v.kind=="snapshot" {snapshots+=1;snapshots<=50}
        else {false}
    }).collect();
    Ok(GameVersions {versions,cached})
}
pub async fn loader_versions(client: &Client, data_dir: &Path, loader: &str, game: &str) -> Result<Vec<LoaderVersion>,String> {
    if !game.chars().all(|c|c.is_ascii_alphanumeric() || ".-_".contains(c)) {return Err("Geçersiz Minecraft sürümü".into());}
    match loader {
        "fabric" => {
            let url=format!("https://meta.fabricmc.net/v2/versions/loader/{game}");
            let (text,_) = cached_get(client,&url,&data_dir.join(format!("cache/fabric-{game}.json"))).await?;
            let v:serde_json::Value=serde_json::from_str(&text).map_err(|e|e.to_string())?;
            Ok(v.as_array().ok_or("Fabric sürüm listesi geçersiz")?.iter().filter_map(|item| {
                Some(LoaderVersion {version:item.get("loader")?.get("version")?.as_str()?.to_owned(),stable:item.get("loader")?.get("stable")?.as_bool().unwrap_or(false)})
            }).collect())
        },
        "forge" => {
            let (text,_) = cached_get(client,FORGE,&data_dir.join("cache/forge.xml")).await?;
            let pattern=Regex::new(r"<version>([^<]+)</version>").map_err(|e|e.to_string())?;
            let mut versions:Vec<LoaderVersion> = pattern.captures_iter(&text).filter_map(|c| {
                let full=c.get(1)?.as_str();
                let suffix=full.strip_prefix(game)?.strip_prefix('-')?;
                if suffix.is_empty() {return None;}
                Some(LoaderVersion{version:suffix.to_string(),stable: !suffix.contains("pre") && !suffix.contains("beta")})
            }).collect();
            versions.reverse();
            Ok(versions)
        },
        "neoforge" => {
            let (text,_) = cached_get(client,NEOFORGE,&data_dir.join("cache/neoforge.xml")).await?;
            let versions=neoforge_builds(&text,game)?;
            if versions.is_empty(){return Err(format!("No official NeoForge builds match Minecraft {game}"));}
            Ok(versions)
        },
        "quilt" => {
            let url=format!("{QUILT}/loader/{game}");
            let (text,_) = cached_get(client,&url,&data_dir.join(format!("cache/quilt-{game}.json"))).await?;
            quilt_builds(&text)
        },
        "vanilla" | "paper" | "spigot" | "purpur" | "velocity" => crate::server_software::available_builds(client,loader,game).await,
        _ => Err("Unsupported server software".into())
    }
}
/// NeoForge versions encode the Minecraft version in the Maven artifact version.
/// 1.21.1 -> 21.1.X, while the year-based 26.2 -> 26.2.0.X.
/// Unknown formats are rejected instead of claiming compatibility.
fn neoforge_prefix(game:&str)->Option<String>{
    let parts:Vec<&str>=game.split('.').collect();
    if parts.first()==Some(&"1") && (parts.len()==2||parts.len()==3) {
        let minor=parts[1].parse::<u32>().ok()?;
        if !(20..=99).contains(&minor){return None;}
        let patch=if parts.len()==3{parts[2].parse::<u32>().ok()?}else{0};
        return Some(format!("{minor}.{patch}."));
    }
    if (parts.len()==2||parts.len()==3) && parts[0].parse::<u32>().ok()? >= 26 {
        let major=parts[0].parse::<u32>().ok()?;
        let minor=parts[1].parse::<u32>().ok()?;
        let patch=if parts.len()==3{parts[2].parse::<u32>().ok()?}else{0};
        return Some(format!("{major}.{minor}.{patch}."));
    }
    None
}
fn neoforge_builds(xml:&str,game:&str)->Result<Vec<LoaderVersion>,String>{
    let Some(prefix)=neoforge_prefix(game) else{return Ok(Vec::new());};
    let re=Regex::new(r"<version>\s*([^<\s]+)\s*</version>").map_err(|e|e.to_string())?;
    let mut builds=re.captures_iter(xml).filter_map(|c|{
        let v=c.get(1)?.as_str();
        if !v.starts_with(&prefix) || !v.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)){return None;}
        let suffix=v.strip_prefix(&prefix)?;
        if !suffix.as_bytes().first().is_some_and(u8::is_ascii_digit){return None;}
        let lower=v.to_ascii_lowercase();
        Some(LoaderVersion{version:v.into(),stable:!lower.contains("beta")&&!lower.contains("alpha")&&!lower.contains("pre")&&!lower.contains("snapshot")})
    }).collect::<Vec<_>>();
    builds.reverse();builds.truncate(70);
    Ok(builds)
}
fn quilt_builds(text:&str)->Result<Vec<LoaderVersion>,String>{
    let value:serde_json::Value=serde_json::from_str(text).map_err(|e|format!("Invalid Quilt loader metadata: {e}"))?;
    let entries=value.as_array().ok_or("Invalid Quilt loader list")?;
    let mut seen=std::collections::HashSet::new();
    let result=entries.iter().filter_map(|item|{
        let loader=item.get("loader")?;
        let version=loader.get("version")?.as_str()?;
        if version.is_empty()||version.len()>90||!version.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b))||!seen.insert(version.to_string()){return None;}
        let lower=version.to_ascii_lowercase();
        Some(LoaderVersion{version:version.into(),stable:!lower.contains("beta")&&!lower.contains("alpha")&&!lower.contains("rc")})
    }).take(70).collect::<Vec<_>>();
    if result.is_empty(){return Err("No Quilt loader builds available for this Minecraft version".into());}
    Ok(result)
}

/// Quilt's official metadata publishes an integrity hash with each installer.
pub async fn quilt_installer(client:&Client)->Result<(String,String),String>{
    let response=client.get(format!("{QUILT}/installer")).send().await.map_err(|e|format!("Quilt metadata unavailable: {e}"))?
        .error_for_status().map_err(|e|format!("Quilt metadata error: {e}"))?;
    let data:serde_json::Value=response.json().await.map_err(|e|e.to_string())?;
    let items=data.as_array().ok_or("Invalid Quilt installer listing")?;
    for item in items {
        let Some(version)=item.get("version").and_then(|v|v.as_str()) else{continue};
        if version.contains("beta")||version.contains("alpha")||version.contains("rc"){continue;}
        let Some(link)=item.get("url").and_then(|v|v.as_str()) else{continue};
        let Some(checksum)=item.get("hashes").and_then(|v|v.get("sha256")).and_then(|v|v.as_str()) else{continue};
        let Ok(url)=url::Url::parse(link) else{continue};
        if url.scheme()=="https"&&url.host_str()==Some("maven.quiltmc.org")&&url.port().is_none()&&
           checksum.len()==64&&checksum.bytes().all(|b|b.is_ascii_hexdigit()){
            return Ok((link.into(),checksum.to_lowercase()));
        }
    }
    Err("No verified stable Quilt installer is available".into())
}

pub async fn required_java(client:&Client, game_version_url:&str) -> Result<u32,String> {
    let parsed=url::Url::parse(game_version_url).map_err(|e|e.to_string())?;
    if parsed.scheme()!="https" || parsed.host_str()!=Some("piston-meta.mojang.com") {return Err("Mojang sürüm URL'si geçersiz".into());}
    let v:serde_json::Value=client.get(parsed).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
    let required = v.get("javaVersion").and_then(|v|v.get("majorVersion")).and_then(|v|v.as_u64()).ok_or("Mojang gerekli Java sürümünü bildirmedi")?;
    u32::try_from(required).map_err(|e|e.to_string())
}

/// Mojang's per-version metadata is authoritative. Cache exact Java minima so
/// launching an already inspected server doesn't depend on network access.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JavaRequirement { pub game_version: String, pub major: u32, pub source: String }

fn historical_java_minimum(version:&str)->Option<u32>{
    // Documented release families only; unknown/snapshot versions require Mojang metadata.
    let parts:Vec<&str>=version.split('.').collect();
    if parts.len()<2 || parts.len()>3 || parts[0]!="1" {return None;}
    let minor=parts[1].parse::<u32>().ok()?;
    let patch=if parts.len()==3 {parts[2].parse::<u32>().ok()?}else{0};
    match minor {
        0..=16=>Some(8),17=>Some(16),18..=19=>Some(17),
        20=>Some(if patch>=5 {21}else{17}),21=>Some(21),_=>None,
    }
}

/// Remember requirements fetched during a new server installation as well.
pub fn remember_java_requirement(data_dir:&Path,version:&str,major:u32){
    if version.is_empty() || version.len()>60 || !(8..=100).contains(&major) ||
       !version.bytes().all(|b|b.is_ascii_alphanumeric()||b".-_".contains(&b)){return;}
    let cache=data_dir.join("cache").join(format!("java-{}.json",version.replace('.',"_")));
    let record=JavaRequirement{game_version:version.into(),major,source:"mojang".into()};
    if let Some(parent)=cache.parent(){let _=fs::create_dir_all(parent);}
    if let Ok(content)=serde_json::to_vec(&record){let _=fs::write(cache,content);}
}

pub async fn java_requirement(client:&Client,data_dir:&Path,version:&str)->Result<JavaRequirement,String>{
    if version.is_empty() || version.len()>60 || !version.bytes().all(|b|b.is_ascii_alphanumeric()||b".-_".contains(&b)) {
        return Err("Invalid Minecraft version identifier".into());
    }
    let filename=format!("java-{}.json",version.replace('.',"_"));
    let cache=data_dir.join("cache").join(filename);
    if let Ok(bytes)=fs::read(&cache){
        if let Ok(saved)=serde_json::from_slice::<JavaRequirement>(&bytes){
            if saved.game_version==version && (8..=100).contains(&saved.major){
                return Ok(JavaRequirement{source:"cached".into(),..saved});
            }
        }
    }
    // Network resolution is attempted once for uncached versions. For known
    // historical releases, an offline fallback is available but labeled as such.
    let lookup=async{
        let manifest:serde_json::Value=client.get(MOJANG).send().await.map_err(|e|e.to_string())?
            .error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
        let entries=manifest.get("versions").and_then(|v|v.as_array()).ok_or("Invalid Mojang version manifest")?;
        let url=entries.iter().find(|v|v.get("id").and_then(|s|s.as_str())==Some(version))
            .and_then(|v|v.get("url")).and_then(|v|v.as_str()).ok_or("Minecraft version absent from Mojang manifest")?;
        required_java(client,url).await
    }.await;
    match lookup {
        Ok(major) if (8..=100).contains(&major)=>{
            let data=JavaRequirement{game_version:version.into(),major,source:"mojang".into()};
            remember_java_requirement(data_dir,version,major);
            Ok(data)
        }
        Ok(_)=>Err("Mojang reported an unsupported Java runtime version".into()),
        Err(error)=>{
            if let Some(major)=historical_java_minimum(version){
                Ok(JavaRequirement{game_version:version.into(),major,source:"historical".into()})
            }else{
                Err(format!("Cannot verify Java requirement for Minecraft {version}. Connect to the internet and retry: {error}"))
            }
        }
    }
}
#[cfg(test)] mod tests {
 use super::*;
 #[test] fn historical_java_boundaries(){
   assert_eq!(historical_java_minimum("1.16.5"),Some(8));
   assert_eq!(historical_java_minimum("1.17.1"),Some(16));
   assert_eq!(historical_java_minimum("1.20.4"),Some(17));
   assert_eq!(historical_java_minimum("1.20.5"),Some(21));
   assert_eq!(historical_java_minimum("1.21.10"),Some(21));
   assert_eq!(historical_java_minimum("26.3"),None);
   assert_eq!(historical_java_minimum("25w45a"),None);
 }
 #[test] fn neoforge_prefixes_and_version_mapping(){
    assert_eq!(neoforge_prefix("1.21.1").as_deref(),Some("21.1."));
    assert_eq!(neoforge_prefix("1.21").as_deref(),Some("21.0."));
    assert_eq!(neoforge_prefix("26.3").as_deref(),Some("26.3.0."));
    assert_eq!(neoforge_prefix("26.2.1").as_deref(),Some("26.2.1."));
    assert_eq!(neoforge_prefix("25w50a"),None);
    let xml="<metadata><versioning><versions><version>21.1.14</version><version>21.2.3</version><version>21.1.15-beta</version><version>26.3.0.9</version></versions></versioning></metadata>";
    let v=neoforge_builds(xml,"1.21.1").unwrap();
    assert_eq!(v.len(),2);assert_eq!(v[0].version,"21.1.15-beta");assert!(!v[0].stable);
    assert!(neoforge_builds(xml,"26.3").unwrap().iter().any(|v|v.version=="26.3.0.9"));
 }
 #[test] fn quilt_loader_metadata_uses_exact_game_versions(){
    let json=r#"[{"loader":{"version":"0.31.0-beta.1"}},{"loader":{"version":"0.30.2"}}]"#;
    let v=quilt_builds(json).unwrap();assert_eq!(v.len(),2);assert!(!v[0].stable);assert!(v[1].stable);
    assert!(quilt_builds("[]").is_err());
 }
 #[test] fn parse_year_versions_as_strings() {
   let value=r#"{"versions":[{"id":"26.3.1","type":"release","url":"https://piston-meta.mojang.com/v.json"}]}"#;
   let parsed:MojangManifest=serde_json::from_str(value).unwrap();
   assert_eq!(parsed.versions[0].id,"26.3.1");
 }
}
