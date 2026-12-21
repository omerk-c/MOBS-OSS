use crate::{model::{CreateServer, Server, TaskProgress}, AppState, java, versions};
use tauri::{AppHandle, Emitter, State};
use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use sha1::Sha1;
use std::time::Duration;
use std::{fs, path::{Path,PathBuf}};
use tokio::{fs::File,io::{AsyncReadExt,AsyncWriteExt},process::Command};
use uuid::Uuid;

fn safe_component(v: &str) -> bool {
    !v.is_empty() && v.len() <= 90 && v.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) && v != "." && v != ".."
}
fn progress(app: &AppHandle, id: &str, step:&str, received:u64, total:Option<u64>, message:&str) {
    let _=app.emit("mobs:installation", TaskProgress {id:id.into(),step:step.into(),received,total,message:message.into()});
}
/// Downloads are restricted to the official providers for the selected software.
/// Hashes are mandatory whenever the provider publishes a trusted digest.
async fn download(app:&AppHandle, url:&str, output:&Path, task:&str,
                  expected_sha256:Option<&str>, expected_sha1:Option<&str>, allowed_hosts:&[&str])->Result<(),String> {
    let original=url::Url::parse(url).map_err(|_| "Invalid server artifact URL")?;
    if !versions::approved_artifact_url(&original,allowed_hosts){return Err("Untrusted server artifact URL".into());}
    let http=versions::artifact_client(allowed_hosts,Duration::from_secs(300))?;
    let response=http.get(original).send().await.map_err(|_|"Server artifact request failed")?;
    if !response.status().is_success() || !versions::approved_artifact_url(response.url(),allowed_hosts) {
        return Err("Server artifact response was not approved".into());
    }
    let total=response.content_length();
    if total.is_some_and(|n|n>500_000_000){return Err("Server download exceeds the 500 MB limit".into());}
    let tmp=output.with_extension("part");
    let mut file=File::create(&tmp).await.map_err(|e|e.to_string())?;
    let mut chunks=response.bytes_stream(); let mut count=0u64;
    let mut hash256=Sha256::new(); let mut hash1=Sha1::new();
    let mut header=Vec::with_capacity(4);
    let result:Result<(),String>=async {
        while let Some(chunk)=chunks.next().await {
            let chunk=chunk.map_err(|e|e.to_string())?;
            count=count.checked_add(chunk.len() as u64).ok_or("Download size overflow")?;
            if count>500_000_000 {return Err("Server download exceeds the 500 MB limit".into());}
            if header.len()<4 {header.extend_from_slice(&chunk[..chunk.len().min(4-header.len())]);}
            hash256.update(&chunk); hash1.update(&chunk);
            file.write_all(&chunk).await.map_err(|e|e.to_string())?;
            progress(app,task,"download",count,total,"Server software downloading");
        }
        file.flush().await.map_err(|e|e.to_string())?;
        if count<4 || header.as_slice()!=b"PK\x03\x04" {return Err("Downloaded file is not a Java JAR archive".into());}
        if let Some(want)=expected_sha256 {
            if format!("{:x}",hash256.finalize())!=want.to_ascii_lowercase(){return Err("Server JAR SHA-256 mismatch".into());}
        }
        if let Some(want)=expected_sha1 {
            if format!("{:x}",hash1.finalize())!=want.to_ascii_lowercase(){return Err("Official Mojang SHA-1 mismatch".into());}
        }
        Ok(())
    }.await;
    drop(file);
    if let Err(e)=result {let _=tokio::fs::remove_file(&tmp).await;return Err(e);}
    // Unlike a prefix-only magic check, this also requires a ZIP central directory.
    let archive_result=std::fs::File::open(&tmp).map_err(|e|e.to_string())
        .and_then(|f|zip::ZipArchive::new(f).map_err(|e|format!("Invalid server JAR: {e}")))
        .and_then(|zip|if zip.len()==0{Err("Empty server JAR".into())}else{Ok(())});
    if let Err(e)=archive_result {let _=tokio::fs::remove_file(&tmp).await;return Err(e);}
    tokio::fs::rename(&tmp,output).await.map_err(|e|e.to_string())
}

fn forge_args(dir:&Path)->Result<Option<PathBuf>,String>{
    let mut pending=vec![(dir.join("libraries"),0u8)];
    let target=if cfg!(windows){"win_args.txt"}else{"unix_args.txt"};
    while let Some((p,depth))=pending.pop(){
        if depth>9 || !p.is_dir(){continue;}
        for entry in fs::read_dir(&p).map_err(|e|e.to_string())?.flatten(){
            let path=entry.path();
            if path.is_symlink(){continue;}
            if path.is_dir(){pending.push((path,depth+1));}
            else if path.file_name().and_then(|f|f.to_str())==Some(target){return Ok(Some(path.strip_prefix(dir).map_err(|e|e.to_string())?.to_path_buf()));}
        }
    }
    Ok(None)
}
async fn forge_checksum(state:&AppState,url:&str)->Option<String>{
    let res=state.http.get(format!("{url}.sha256")).send().await.ok()?.error_for_status().ok()?.text().await.ok()?;
    let hash=res.split_whitespace().next()?;
    if hash.len()==64 && hash.chars().all(|c|c.is_ascii_hexdigit()){Some(hash.to_lowercase())}else{None}
}
async fn run_installer(java_path:&str, jar:&Path, workdir:&Path)->Result<(),String>{
    let output=tokio::time::timeout(Duration::from_secs(900),Command::new(java_path).arg("-jar").arg(jar).arg("--installServer")
        .current_dir(workdir).kill_on_drop(true).output()).await
        .map_err(|_|"Forge/NeoForge installer timed out after 15 minutes".to_string())?
        .map_err(|e|format!("Forge/NeoForge installer çalıştırılamadı: {e}"))?;
    if !output.status.success(){
        let logs=format!("{}\n{}",String::from_utf8_lossy(&output.stdout),String::from_utf8_lossy(&output.stderr));
        let last=logs.chars().rev().take(2800).collect::<String>().chars().rev().collect::<String>();
        return Err(format!("Forge/NeoForge installer hata kodu {:?}: {last}",output.status.code()));
    }
    Ok(())
}

/// The official Quilt installer creates a nested `server` directory in its cwd.
/// Move only that install into the new staging directory; no existing server is modified.
async fn install_quilt(app:&AppHandle,state:&AppState,java_path:&str,stage:&Path,task:&str,
                       game:&str,loader:&str)->Result<String,String>{
    let (url,checksum)=versions::quilt_installer(&state.http).await?;
    let installer=stage.join("quilt-installer.jar");
    download(app,&url,&installer,task,Some(&checksum),None,&["maven.quiltmc.org"]).await?;
    progress(app,task,"install",0,None,"Quilt installer is setting up the server");
    let output=tokio::time::timeout(Duration::from_secs(900),Command::new(java_path)
        .arg("-jar").arg(&installer).args(["install","server",game,loader,"--download-server"])
        .current_dir(stage).kill_on_drop(true).output()).await
        .map_err(|_|"Quilt installer timed out after 15 minutes".to_string())?
        .map_err(|e|format!("Could not run Quilt installer: {e}"))?;
    if !output.status.success(){
        let logs=format!("{}\n{}",String::from_utf8_lossy(&output.stdout),String::from_utf8_lossy(&output.stderr));
        let last=logs.chars().rev().take(2800).collect::<String>().chars().rev().collect::<String>();
        return Err(format!("Quilt installer failed (exit {:?}): {last}",output.status.code()));
    }
    let nested=stage.join("server");
    let launcher=nested.join("quilt-server-launch.jar");
    if nested.is_symlink()||!nested.is_dir()||launcher.is_symlink()||!launcher.is_file(){
        return Err("Quilt installer did not create a safe server launcher".into());
    }
    for item in fs::read_dir(&nested).map_err(|e|e.to_string())? {
        let item=item.map_err(|e|e.to_string())?;
        let src=item.path();
        if src.is_symlink(){return Err("Quilt installer produced a symbolic link".into());}
        let dest=stage.join(item.file_name());
        if dest.exists(){return Err(format!("Quilt installation conflicts with existing staged file: {}",dest.display()));}
        fs::rename(&src,&dest).map_err(|e|e.to_string())?;
    }
    fs::remove_dir(&nested).map_err(|e|e.to_string())?;
    fs::remove_file(&installer).map_err(|e|e.to_string())?;
    let launcher=stage.join("quilt-server-launch.jar");
    if !launcher.is_file(){return Err("Quilt server launcher is missing after installation".into());}
    Ok("quilt-server-launch.jar".into())
}

/// Spigot distributes BuildTools, not ready-to-run server binaries. Run it in
/// its own staging folder and move only the generated server JAR to the server.
async fn build_spigot(app:&AppHandle,state:&AppState,java_path:&str,stage:&Path,task:&str,game:&str)->Result<String,String>{
    let git=std::process::Command::new("git").arg("--version").output()
        .map_err(|_|"Spigot BuildTools requires Git to be installed".to_string())?;
    if !git.status.success(){return Err("Git is required by Spigot BuildTools".into());}
    let work=stage.join("buildtools");
    tokio::fs::create_dir(&work).await.map_err(|e|e.to_string())?;
    let tool=work.join("BuildTools.jar");
    download(app,"https://hub.spigotmc.org/jenkins/job/BuildTools/lastSuccessfulBuild/artifact/target/BuildTools.jar",
        &tool,task,None,None,&["hub.spigotmc.org"]).await?;
    progress(app,task,"install",0,None,"Spigot BuildTools compiling server locally; this may take a while");
    let mut command=Command::new(java_path);
    command.arg("-jar").arg("BuildTools.jar").arg("--rev").arg(game)
       .arg("--output-dir").arg(".").arg("--final-name").arg("spigot-server.jar")
       .current_dir(&work).kill_on_drop(true);
    let result=tokio::time::timeout(Duration::from_secs(1800),command.output()).await
       .map_err(|_|"Spigot BuildTools timed out after 30 minutes".to_string())?
       .map_err(|e|format!("Failed to run Spigot BuildTools: {e}"))?;
    if !result.status.success(){
        let logs=format!("{}\n{}",String::from_utf8_lossy(&result.stdout),String::from_utf8_lossy(&result.stderr));
        let tail=logs.chars().rev().take(2200).collect::<String>().chars().rev().collect::<String>();
        let _=tokio::fs::write(stage.join("buildtools-error.log"),logs.chars().take(200_000).collect::<String>()).await;
        let _=tokio::fs::remove_dir_all(&work).await;
        return Err(format!("Spigot BuildTools failed (exit {:?}): {tail}",result.status.code()));
    }
    let built=work.join("spigot-server.jar");
    if !built.is_file(){return Err("BuildTools completed without producing spigot-server.jar".into());}
    let mut stream=File::open(&built).await.map_err(|e|e.to_string())?;
    let mut header=[0u8;4];
    stream.read_exact(&mut header).await.map_err(|e|e.to_string())?;
    if &header!=b"PK\x03\x04" {return Err("Spigot output is not a Java JAR".into());}
    let size=stream.metadata().await.map_err(|e|e.to_string())?.len();
    if size<1024 || size>500_000_000 {return Err("Unexpected Spigot server JAR size".into());}
    drop(stream);
    let built_zip=std::fs::File::open(&built).map_err(|e|e.to_string())?;
    let archive=zip::ZipArchive::new(built_zip).map_err(|e|format!("Invalid Spigot output JAR: {e}"))?;
    if archive.len()==0{return Err("Empty Spigot output JAR".into());}
    drop(archive);
    // Do not bundle or distribute BuildTools output. Only the locally built JAR is kept.
    let filename="server.jar";
    tokio::fs::copy(&built,stage.join(filename)).await.map_err(|e|e.to_string())?;
    tokio::fs::remove_dir_all(&work).await.map_err(|e|format!("Could not clean BuildTools workspace: {e}"))?;
    Ok(filename.into())
}

#[tauri::command]
pub async fn create_server(app:AppHandle,state:State<'_,AppState>,input:CreateServer)->Result<Server,String>{
    if input.name.trim().len()<2 || input.name.len()>64 || input.name.chars().any(|c|c=='\n'||c=='\r') {return Err("Sunucu adı 2–64 karakter olmalı".into());}
    if !safe_component(&input.game_version) || !safe_component(&input.loader_version){return Err("Sürüm adı geçersiz".into());}
    if !matches!(input.loader.as_str(),"fabric"|"forge"|"quilt"|"neoforge"|"vanilla"|"paper"|"spigot"|"purpur"|"velocity") {return Err("Unsupported server software".into());}
    if !(512..=65536).contains(&input.memory_mb){return Err("RAM 512–65536 MB olmalı".into());}
    if input.loader!="velocity" {
        if !input.eula_accepted {return Err("Devam etmek için Minecraft EULA onayı gereklidir".into());}
    }
    let task=Uuid::new_v4().to_string();
    progress(&app,&task,"metadata",0,None,"Resmî sürümler kontrol ediliyor");
    let need=if input.loader=="velocity" {
        let versions=crate::server_software::velocity_versions(&state.http).await?;
        if !versions.contains(&input.game_version){return Err("Unknown or unsupported stable Velocity release".into());}
        let available=versions::loader_versions(&state.http,&state.data_dir,"velocity",&input.game_version).await?;
        if !available.iter().any(|v|v.version==input.loader_version){return Err("Velocity build is not available".into());}
        crate::server_software::velocity_java_requirement(&input.game_version).ok_or("Unsupported Velocity runtime")?
    }else{
        let list=versions::game_versions(&state.http,&state.data_dir).await?;
        if list.cached {return Err("Sunucu kurarken güncel çevrimiçi sürüm doğrulaması gerekiyor".into());}
        let game=list.versions.iter().find(|v|v.id==input.game_version).ok_or("Minecraft sürümü resmî listede yok")?;
        if input.loader=="spigot" && game.kind!="release" {return Err("Spigot BuildTools supports release Minecraft versions only".into());}
        let available=versions::loader_versions(&state.http,&state.data_dir,&input.loader,&input.game_version).await?;
        if !available.iter().any(|v|v.version==input.loader_version){return Err("Seçilen yükleyici sürümü bu Minecraft sürümüyle eşleşmiyor".into());}
        let need=versions::required_java(&state.http,&game.url).await?;
        versions::remember_java_requirement(&state.data_dir,&input.game_version,need);
        need
    };
    let java_path=if input.java_path.trim().is_empty(){"java"}else{&input.java_path};
    let found=java::probe(java_path)?;
    if found.major<need{return Err(format!("{} {} için en az Java {} gerekli; bulunan Java {}",if input.loader=="velocity"{"Velocity"}else{"Minecraft"},input.game_version,need,found.major));}
    let base=PathBuf::from(&input.root);
    fs::create_dir_all(&base).map_err(|e|format!("Sunucu kök klasörü oluşturulamadı: {e}"))?;
    let base=fs::canonicalize(base).map_err(|e|e.to_string())?;
    let slug:String=input.name.trim().chars().map(|c|if c.is_ascii_alphanumeric()||c=='-'||c=='_' {c.to_ascii_lowercase()}else{'-'}).collect();
    let slug=slug.trim_matches('-');
    if slug.is_empty(){return Err("Sunucu adında en az bir Latin harf veya rakam bulunmalı".into());}
    let final_path=base.join(slug);
    if final_path.exists(){return Err("Bu isimde bir klasör zaten var; mevcut dosyalar korunuyor".into());}
    let stage=base.join(format!(".mobs-staging-{task}"));
    fs::create_dir(&stage).map_err(|e|e.to_string())?;
    let install_result:Result<(String,String),String>=async {
        let jar_name=match input.loader.as_str(){
            "fabric"=>"fabric-server-launch.jar", "forge"=>"forge-installer.jar",
            "neoforge"=>"neoforge-installer.jar", "quilt"=>"quilt-server-launch.jar", "velocity"=>"velocity.jar",_=>"server.jar"
        };
        let jar=stage.join(jar_name);
        if matches!(input.loader.as_str(),"vanilla"|"paper"|"purpur"|"velocity"){
            let version_url=if input.loader=="velocity"{String::new()}else{
                versions::game_versions(&state.http,&state.data_dir).await?.versions.into_iter()
                    .find(|v|v.id==input.game_version).ok_or("Minecraft version disappeared during install")?.url
            };
            let artifact=crate::server_software::resolve_artifact(&state.http,&input.loader,&input.game_version,&version_url,&input.loader_version).await?;
            let allowed:&[&str]=match input.loader.as_str(){
                "vanilla"=>&["piston-data.mojang.com","launcher.mojang.com"],
                "paper"|"velocity"=>&["fill-data.papermc.io","fill.papermc.io"],
                "purpur"=>&["api.purpurmc.org"],
                _=>return Err("Unsupported direct-download provider".into()),
            };
            download(&app,&artifact.url,&jar,&task,artifact.sha256.as_deref(),artifact.sha1.as_deref(),allowed).await?;
            Ok(("jar".into(),jar_name.into()))
        }else if input.loader=="spigot" {
            let name=build_spigot(&app,&state,java_path,&stage,&task,&input.game_version).await?;
            Ok(("jar".into(),name))
        }else if input.loader=="fabric" {
            progress(&app,&task,"metadata",0,None,"Fabric installer sürümü aranıyor");
            let installers:serde_json::Value=state.http.get("https://meta.fabricmc.net/v2/versions/installer").send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
            let installer=installers.as_array().ok_or_else(|| "Fabric installer verisi geçersiz".to_string())?.iter().find(|v|v.get("stable").and_then(|v|v.as_bool())==Some(true)).and_then(|v|v.get("version")).and_then(|v|v.as_str()).ok_or_else(|| "Kararlı Fabric installer bulunamadı".to_string())?;
            if !safe_component(installer){return Err("Fabric installer sürümü geçersiz".into());}
            let link=format!("https://meta.fabricmc.net/v2/versions/loader/{}/{}/{}/server/jar",input.game_version,input.loader_version,installer);
            download(&app,&link,&jar,&task,None,None,&["meta.fabricmc.net"]).await?;
            Ok(("jar".into(),jar_name.into()))
        }else if input.loader=="quilt" {
            let name=install_quilt(&app,&state,java_path,&stage,&task,&input.game_version,&input.loader_version).await?;
            Ok(("jar".into(),name))
        }else if input.loader=="neoforge" {
            let build=&input.loader_version;
            let url=format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{build}/neoforge-{build}-installer.jar");
            // The official Maven host provides a SHA-256 file; do not run an unverified installer.
            let checksum=forge_checksum(&state,&url).await.ok_or("NeoForge Maven SHA-256 is unavailable; refusing unverified installer")?;
            download(&app,&url,&jar,&task,Some(&checksum),None,&["maven.neoforged.net"]).await?;
            progress(&app,&task,"install",0,None,"NeoForge server components are being installed");
            run_installer(java_path,&jar,&stage).await?;
            let args=forge_args(&stage)?.ok_or("NeoForge installed without a recognized Java argument file")?;
            Ok(("args".into(),args.to_string_lossy().to_string()))
        }else{
            let full=format!("{}-{}",input.game_version,input.loader_version);
            let link=format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{full}/forge-{full}-installer.jar");
            let checksum=forge_checksum(&state,&link).await;
            download(&app,&link,&jar,&task,checksum.as_deref(),None,&["maven.minecraftforge.net"]).await?;
            progress(&app,&task,"install",0,None,"Forge sunucu bileşenleri kuruluyor");
            run_installer(java_path,&jar,&stage).await?;
            // Modern Forge uses argument files. Older Forge may ship a universal jar instead.
            if let Some(args)=forge_args(&stage)?{Ok(("args".into(),args.to_string_lossy().to_string()))}
            else {
                let mut universal=None;
                for entry in fs::read_dir(&stage).map_err(|e|e.to_string())?.flatten(){
                    let path=entry.path();
                    let name=path.file_name().and_then(|s|s.to_str()).unwrap_or("").to_string();
                    if name.starts_with("forge-") && name.ends_with(".jar") && !name.ends_with("-installer.jar") {universal=Some(name);break;}
                }
                universal.map(|name|("jar".into(),name)).ok_or_else(|| "Forge kuruldu ancak tanınan başlatma girdisi bulunamadı".to_string())
            }
        }
    }.await;
    let (launch_kind,launch_target)=match install_result{
        Ok(v)=>v,
        Err(e)=>{progress(&app,&task,"error",0,None,&e);return Err(format!("Kurulum tamamlanamadı: {e}. Kurtarma klasörü: {}",stage.display()));}
    };
    if input.loader!="velocity" {
        // Only a positive user action permits writing eula=true to Minecraft game servers.
        fs::write(stage.join("eula.txt"), "# User explicitly accepted Minecraft EULA via MOBS\neula=true\n").map_err(|e|e.to_string())?;
        fs::write(stage.join("server.properties"),"online-mode=true\nenable-rcon=false\n").map_err(|e|e.to_string())?;
    }
    // Velocity is not a game server. It generates velocity.toml and forwarding.secret
    // on first boot; we do not manufacture incompatible defaults or disable auth.

    fs::rename(&stage,&final_path).map_err(|e|format!("Kurulum hedefe taşınamadı; dosyalar korunuyor: {e}"))?;
    let server=Server{id:Uuid::new_v4().to_string(),name:input.name,folder:final_path.to_string_lossy().to_string(),game_version:input.game_version,
        loader:input.loader,loader_version:input.loader_version,java_path:java_path.to_string(),memory_mb:input.memory_mb,launch_kind,launch_target};
    let db=state.db.lock().map_err(|_|"Veritabanı kilitlendi".to_string())?;
    crate::storage::insert(&db,&server)?;
    progress(&app,&task,"complete",1,Some(1),"Sunucu kuruldu");
    Ok(server)
}
#[cfg(test)] mod tests {
 use super::*;
 #[test] fn directory_component_rejects_traversal(){for bad in ["../", "", "a/b", "..", "a\\b"] {assert!(!safe_component(bad));}assert!(safe_component("26.3.1"));}
}
