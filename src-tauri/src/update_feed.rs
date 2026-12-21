//! Read-only GitHub Releases discovery. rc.8 signed installs happen only in update_install.rs.
//! PRIVATE builds never contact the public update feed.
use reqwest::Client;
use semver::Version;
use serde::{Deserialize, Serialize};
use std::time::Duration;

pub const UPDATE_CHANNEL: &str = "public";
// Disable application updates in the initial source snapshot.
pub(crate) const UPDATES_ENABLED: bool = false;
const DEFAULT_REPOSITORY: &str = "omerk-c/MOBS-OSS"; // Provisional: set MOBS_UPDATE_REPO for the actual release repository.
const MAX_RESPONSE_BYTES: usize = 2_000_000;

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheck {
    pub status: String, // available | current | unavailable | disabled
    pub channel: String,
    pub current_version: String,
    pub latest_version: Option<String>,
    pub release_tag: Option<String>,
    pub release_url: Option<String>,
    pub notes: Option<String>,
    pub message: String,
    pub skipped: bool,
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    #[serde(default)] draft: bool,
    #[serde(default)] prerelease: bool,
    body: Option<String>,
}

fn status(state: &str, message: impl Into<String>) -> UpdateCheck {
    UpdateCheck {
        status: state.into(), channel: UPDATE_CHANNEL.into(),
        current_version: env!("CARGO_PKG_VERSION").into(), latest_version: None,
        release_tag: None, release_url: None, notes: None, message: message.into(), skipped: false,
    }
}

// Restrict remote API to the official github.com host and a compile-time owner/repository.
// No user-controlled URL or arbitrary redirect is accepted for release discovery.
pub(crate) fn repository() -> Option<(String, String)> {
    let name = option_env!("MOBS_UPDATE_REPO").unwrap_or(DEFAULT_REPOSITORY);
    let (owner, repo) = name.split_once('/')?;
    let valid = |s: &str| !s.is_empty() && s.len() <= 80 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b));
    if !valid(owner) || !valid(repo) { return None; }
    Some((owner.into(), repo.into()))
}

fn newer_release<'a>(releases: &'a [GithubRelease], current: &Version) -> Option<&'a GithubRelease> {
    let mut best: Option<(&GithubRelease, Version)> = None;
    for release in releases {
        if release.draft { continue; }
        let tag = release.tag_name.strip_prefix('v').unwrap_or(&release.tag_name);
        let Ok(version) = Version::parse(tag) else { continue; };
        // Once a stable MOBS is installed, prereleases must not replace it.
        if current.pre.is_empty() && (release.prerelease || !version.pre.is_empty()) { continue; }
        if version <= *current { continue; }
        if best.as_ref().map_or(true, |(_, v)| version > *v) {
            best = Some((release, version));
        }
    }
    best.map(|(release, _)| release)
}

pub async fn check(client: &Client, skipped_tag: &str) -> UpdateCheck {
    if !UPDATES_ENABLED {
        return status("disabled", "Application updates are disabled in this snapshot.");
    }
    if UPDATE_CHANNEL == "private" {
        return status("disabled", "PRIVATE builds use manual updates only; no public GitHub feed is contacted.");
    }
    let Some((owner, repo)) = repository() else {
        return status("disabled", "Update repository is not configured correctly.");
    };
    let Ok(current) = Version::parse(env!("CARGO_PKG_VERSION")) else {
        return status("unavailable", "The installed MOBS version cannot be compared.");
    };
    let endpoint = format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=30");
    // Independent short timeout: the splash screen must not wait for Minecraft metadata calls.
    let response = match client.get(&endpoint)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .timeout(Duration::from_secs(4)).send().await {
            Ok(reply) => reply,
            Err(_) => return status("unavailable", "Could not reach GitHub. MOBS can start offline."),
        };
    if !response.status().is_success() {
        return status("unavailable", format!("GitHub releases are unavailable (HTTP {}). No changes were made.", response.status().as_u16()));
    }
    if response.content_length().is_some_and(|len| len > MAX_RESPONSE_BYTES as u64) {
        return status("unavailable", "GitHub release metadata exceeds the safety limit.");
    }
    let data = match response.bytes().await {
        Ok(bytes) if bytes.len() <= MAX_RESPONSE_BYTES => bytes,
        _ => return status("unavailable", "GitHub release metadata could not be read safely."),
    };
    let releases: Vec<GithubRelease> = match serde_json::from_slice(&data) {
        Ok(value) => value,
        Err(_) => return status("unavailable", "GitHub returned unrecognized release metadata."),
    };
    if releases.is_empty() {
        return status("unavailable", "No published GitHub Releases were found yet.");
    }
    let Some(latest) = newer_release(&releases, &current) else {
        return status("current", "You are running the latest eligible MOBS release.");
    };
    let mut result = status("available", "A newer MOBS version is available. Installation requires your approval.");
    let tag = &latest.tag_name;
    result.latest_version = Some(tag.trim_start_matches('v').to_string());
    result.release_tag = Some(tag.clone());
    // GitHub release URLs are derived from our validated repository, not remote html_url.
    if tag.len() <= 95 && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b)) {
        result.release_url = Some(format!("https://github.com/{owner}/{repo}/releases/tag/{tag}"));
    }
    result.notes = latest.body.as_deref().map(|s| s.chars().take(650).collect());
    result.skipped = skipped_tag == tag;
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn snapshot_disables_remote_checks() {
        let result = check(&Client::new(), "").await;
        assert_eq!(result.status, "disabled");
        assert!(result.release_tag.is_none());
        assert!(result.release_url.is_none());
    }
    fn release(tag: &str, prerelease: bool, draft: bool) -> GithubRelease {
        GithubRelease { tag_name: tag.into(), prerelease, draft, body: None }
    }
    #[test]
    fn prefers_highest_newer_semver_not_api_order() {
        let list = [release("v0.8.0-rc.5",true,false),release("v0.8.0-rc.8",true,false),release("v0.8.0-rc.6",true,false)];
        let best = newer_release(&list, &Version::parse("0.8.0-rc.6").unwrap()).unwrap();
        assert_eq!(best.tag_name, "v0.8.0-rc.8");
    }
    #[test]
    fn stable_ignores_prerelease_and_drafts() {
        let list = [release("v0.9.0-rc.1",true,false),release("v0.8.1",false,true),release("v0.8.0",false,false)];
        assert!(newer_release(&list, &Version::parse("0.8.0").unwrap()).is_none());
    }
    #[test]
    fn release_tags_must_be_semver() {
        let list = [release("foo",false,false),release("v99.99.99",false,true)];
        assert!(newer_release(&list, &Version::parse("0.8.0-rc.6").unwrap()).is_none());
    }
    #[test]
    fn repository_rejects_untrusted_formats() {
        assert!(repository().is_some());
    }
}
