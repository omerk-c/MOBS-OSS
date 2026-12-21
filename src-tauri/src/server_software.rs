//! Official Minecraft Java server software metadata. Never accept an arbitrary
//! user-supplied download URL or silently switch to another Minecraft version.
use crate::model::LoaderVersion;
use reqwest::Client;
use serde_json::Value;

fn token(value:&str)->bool{
    !value.is_empty() && value.len()<=90 && value.bytes().all(|b|b.is_ascii_alphanumeric()||b"._-".contains(&b)) && value!="." && value!=".."
}
fn build_id(v:&Value)->Option<String>{
    if let Some(s)=v.as_str(){if token(s){return Some(s.to_owned());}}
    if let Some(n)=v.as_u64(){return Some(n.to_string());}
    None
}
fn sha_valid(value:&str, digits:usize)->bool{value.len()==digits && value.bytes().all(|b|b.is_ascii_hexdigit())}

async fn api_json(client:&Client,url:&str)->Result<Value,String>{
    let response=client.get(url).send().await.map_err(|e|format!("Server software API unavailable: {e}"))?
      .error_for_status().map_err(|e|format!("Server software API rejected request: {e}"))?;
    response.json().await.map_err(|e|format!("Invalid server software metadata: {e}"))
}


/// Velocity releases are their own versions (NOT Minecraft versions).
/// Only published stable releases on the official Fill v3 API are offered.
pub async fn velocity_versions(client:&Client)->Result<Vec<String>,String>{
    let value=api_json(client,"https://fill.papermc.io/v3/projects/velocity").await?;
    let groups=value.get("versions").and_then(Value::as_object).ok_or("Invalid Velocity release metadata")?;
    let mut versions=groups.values().filter_map(Value::as_array).flat_map(|v|v.iter())
        .filter_map(Value::as_str)
        .filter(|v|velocity_java_requirement(v).is_some() && token(v) && !v.contains('-'))
        .map(str::to_owned).collect::<Vec<_>>();
    versions.sort_by(|a,b|compare_release(b,a));versions.dedup();versions.truncate(30);
    if versions.is_empty(){return Err("No supported stable Velocity releases available".into());}
    Ok(versions)
}
fn compare_release(a:&str,b:&str)->std::cmp::Ordering{
    let parse=|v:&str|v.split('.').map(|x|x.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    parse(a).cmp(&parse(b))
}
/// Velocity 4.x needs Java 25; Velocity 3.x needs Java 21. Older releases
/// are deliberately excluded rather than guessing minimum JVM requirements.
pub fn velocity_java_requirement(release:&str)->Option<u32>{
    if !token(release)||release.contains('-'){return None;}
    match release.split('.').next()?.parse::<u32>().ok()? {
        3=>Some(21),4=>Some(25),_=>None,
    }
}

pub async fn available_builds(client:&Client,software:&str,game:&str)->Result<Vec<LoaderVersion>,String>{
    if !token(game){return Err("Invalid Minecraft version".into());}
    match software {
        "vanilla"=>Ok(vec![LoaderVersion{version:"official".into(),stable:true}]),
        "spigot"=>Ok(vec![LoaderVersion{version:"buildtools".into(),stable:true}]),
        "velocity"=>{
            if !velocity_versions(client).await?.iter().any(|v|v==game){return Err("Unsupported Velocity release".into());}
            let value=api_json(client,&format!("https://fill.papermc.io/v3/projects/velocity/versions/{game}/builds")).await?;
            let builds=paper_stable_builds(&value);
            if builds.is_empty(){return Err(format!("No stable Velocity builds for {game}"));}
            Ok(builds)
        },
        "paper"=>{
            let value=api_json(client,&format!("https://fill.papermc.io/v3/projects/paper/versions/{game}/builds")).await?;
            let builds=paper_stable_builds(&value);
            if builds.is_empty(){return Err(format!("No stable Paper build is available for Minecraft {game}"));}
            Ok(builds)
        },
        "purpur"=>{
            let value=api_json(client,&format!("https://api.purpurmc.org/v2/purpur/{game}")).await?;
            let builds=purpur_builds(&value);
            if builds.is_empty(){return Err(format!("No Purpur build is available for Minecraft {game}"));}
            Ok(builds)
        },
        _=>Err("Unsupported server software".into()),
    }
}
fn paper_stable_builds(value:&Value)->Vec<LoaderVersion>{
    value.as_array().map(|entries|entries.iter().filter(|v|v.get("channel").and_then(Value::as_str)==Some("STABLE"))
       .filter_map(|v|{
           v.get("downloads")?.get("server:default")?.get("url")?.as_str()?;
           Some(LoaderVersion{version:build_id(v.get("id")?)?,stable:true})
       }).take(60).collect()).unwrap_or_default()
}
fn purpur_builds(value:&Value)->Vec<LoaderVersion>{
    let Some(builds)=value.get("builds") else{return Vec::new()};
    let latest=builds.get("latest").and_then(build_id);
    let mut all=builds.get("all").and_then(Value::as_array).map(|v|v.iter().filter_map(build_id).collect::<Vec<_>>()).unwrap_or_default();
    all.reverse();
    if let Some(latest)=latest {all.retain(|b|b!=&latest);all.insert(0,latest);}
    all.into_iter().take(60).map(|version|LoaderVersion{version,stable:false}).collect()
}

fn resolve_fill_build(value:&Value,build:&str,name:&str)->Result<Artifact,String>{
    let selected=value.as_array().and_then(|a|a.iter().find(|v|
        v.get("channel").and_then(Value::as_str)==Some("STABLE") &&
        v.get("id").and_then(build_id).as_deref()==Some(build)))
        .ok_or_else(||format!("Selected stable {name} build is no longer available"))?;
    let item=selected.get("downloads").and_then(|d|d.get("server:default"))
        .ok_or_else(||format!("{name} has no server artifact"))?;
    let link=item.get("url").and_then(Value::as_str).ok_or("Fill API download URL missing")?;
    let sha=item.get("checksums").and_then(|v|v.get("sha256")).and_then(Value::as_str)
        .ok_or("Fill API SHA-256 missing")?;
    if !sha_valid(sha,64){return Err("Invalid Fill API SHA-256".into());}
    let parsed=url::Url::parse(link).map_err(|e|e.to_string())?;
    if parsed.scheme()!="https" || !matches!(parsed.host_str(),Some("fill-data.papermc.io"|"fill.papermc.io")) || parsed.port().is_some() {
        return Err("Untrusted Fill API download URL".into());
    }
    Ok(Artifact{url:link.into(),sha256:Some(sha.to_lowercase()),sha1:None})
}

#[derive(Debug,Clone)]
pub struct Artifact { pub url:String, pub sha256:Option<String>, pub sha1:Option<String> }

pub async fn resolve_artifact(client:&Client,software:&str,game:&str,version_url:&str,build:&str)->Result<Artifact,String>{
    if !token(game)||!token(build){return Err("Invalid software build".into());}
    match software {
        "vanilla"=>{
            if build!="official" {return Err("Vanilla uses the official Mojang server build".into());}
            let url=url::Url::parse(version_url).map_err(|e|e.to_string())?;
            if url.scheme()!="https"||url.host_str()!=Some("piston-meta.mojang.com")||url.port().is_some(){return Err("Untrusted Mojang version metadata URL".into());}
            let value=api_json(client,version_url).await?;
            let server=value.get("downloads").and_then(|v|v.get("server")).ok_or("This Minecraft version has no official server download")?;
            let download=server.get("url").and_then(Value::as_str).ok_or("Missing Mojang server URL")?;
            let expected=server.get("sha1").and_then(Value::as_str).ok_or("Missing Mojang SHA-1")?;
            if !sha_valid(expected,40){return Err("Invalid Mojang SHA-1".into());}
            let parsed=url::Url::parse(download).map_err(|e|e.to_string())?;
            if parsed.scheme()!="https"||!matches!(parsed.host_str(),Some("piston-data.mojang.com"|"launcher.mojang.com"))||parsed.port().is_some(){return Err("Untrusted Mojang server URL".into());}
            Ok(Artifact{url:download.into(),sha256:None,sha1:Some(expected.to_lowercase())})
        },
        "velocity"=>{
            if velocity_java_requirement(game).is_none(){return Err("Unsupported Velocity release".into());}
            if !velocity_versions(client).await?.iter().any(|v|v==game){return Err("Velocity release is no longer available".into());}
            let value=api_json(client,&format!("https://fill.papermc.io/v3/projects/velocity/versions/{game}/builds")).await?;
            resolve_fill_build(&value,build,"Velocity")
        },
        "paper"=>{
            let value=api_json(client,&format!("https://fill.papermc.io/v3/projects/paper/versions/{game}/builds")).await?;
            let selected=value.as_array().and_then(|a|a.iter().find(|v|v.get("channel").and_then(Value::as_str)==Some("STABLE") && v.get("id").and_then(build_id).as_deref()==Some(build)))
                .ok_or("Requested stable Paper build is no longer available")?;
            let download=selected.get("downloads").and_then(|d|d.get("server:default")).ok_or("Paper build has no server artifact")?;
            let link=download.get("url").and_then(Value::as_str).ok_or("Paper build download URL is missing")?;
            let sha=download.get("checksums").and_then(|v|v.get("sha256")).and_then(Value::as_str).ok_or("Paper SHA-256 is missing")?;
            if !sha_valid(sha,64){return Err("Invalid Paper SHA-256".into());}
            let parsed=url::Url::parse(link).map_err(|e|e.to_string())?;
            if parsed.scheme()!="https"||!matches!(parsed.host_str(),Some("fill-data.papermc.io"|"fill.papermc.io"))||parsed.port().is_some(){return Err("Untrusted Paper download URL".into());}
            Ok(Artifact{url:link.into(),sha256:Some(sha.to_lowercase()),sha1:None})
        },
        "purpur"=>{
            let value=api_json(client,&format!("https://api.purpurmc.org/v2/purpur/{game}")).await?;
            if !purpur_builds(&value).iter().any(|v|v.version==build){return Err("Selected Purpur build is no longer available".into());}
            Ok(Artifact{url:format!("https://api.purpurmc.org/v2/purpur/{game}/{build}/download"),sha256:None,sha1:None})
        },
        _=>Err("Unsupported direct-download server software".into()),
    }
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn sample_paper_response_only_stable(){
        let v=serde_json::json!([
            {"id":15,"channel":"EXPERIMENTAL","downloads":{"server:default":{"url":"https://example.org/file"}}},
            {"id":14,"channel":"STABLE","downloads":{"server:default":{"url":"https://example.org/file"}}}
        ]);
        assert_eq!(paper_stable_builds(&v).iter().map(|v|v.version.as_str()).collect::<Vec<_>>(),vec!["14"]);
    }
    #[test] fn sample_purpur_response_latest_first(){
        let v=serde_json::json!({"builds":{"latest":"2570","all":[2568,2569,2570]}});
        let builds=purpur_builds(&v);
        assert_eq!(builds[0].version,"2570");
        assert!(!builds[0].stable);
    }
    #[test] fn velocity_minimum_java_and_release_order(){
        assert_eq!(velocity_java_requirement("3.5.1"),Some(21));
        assert_eq!(velocity_java_requirement("4.3.1"),Some(25));
        assert_eq!(velocity_java_requirement("4.3.2-SNAPSHOT"),None);
        assert_eq!(velocity_java_requirement("2.0.0"),None);
        assert!(compare_release("4.3.1","4.2.0").is_gt());
    }
    #[test] fn velocity_fill_artifact_rejects_missing_checksum(){
        let value=serde_json::json!([{"id":45,"channel":"STABLE","downloads":{"server:default":{"url":"https://fill-data.papermc.io/test.jar","checksums":{"sha256":"bad"}}}}]);
        assert!(resolve_fill_build(&value,"45","Velocity").is_err());
    }
    #[test] fn reject_path_and_invalid_hash(){
        for t in ["../", "", "a/b", "x?y", "x#z", ".."]{assert!(!token(t));}
        assert!(token("1.21.11"));
        assert!(!sha_valid("bad",64));
    }
}
