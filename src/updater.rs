//! Secure in-app updater for Nuvora Desktop (Windows).
//!
//! Security invariants:
//! - Queries only the official HTTPS GitHub Releases API for `detonnn/Nuvora`.
//! - Accepts installer download URLs strictly under `https://github.com/detonnn/Nuvora/releases/download/`.
//! - Requires explicit user action before downloading or launching an installer.
//! - Runs Inno Setup in-place (`/SILENT /CLOSEAPPLICATIONS /RESTARTAPPLICATIONS`), preserving all user data.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;
use std::path::PathBuf;
use std::time::Duration;

pub const RELEASES_LATEST_API: &str = "https://api.github.com/repos/detonnn/Nuvora/releases/latest";
pub const TRUSTED_DOWNLOAD_PREFIX: &str = "https://github.com/detonnn/Nuvora/releases/download/";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateCheckResult {
    pub ok: bool,
    pub available: bool,
    pub current_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asset_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

fn parse_semver(raw: &str) -> (u64, u64, u64) {
    let cleaned = raw.trim().trim_start_matches(['v', 'V']);
    let core = cleaned.split(['-', '+']).next().unwrap_or("");
    let mut parts = core.split('.').map(|p| p.parse::<u64>().unwrap_or(0));
    (
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

pub fn compare_semver(current: &str, latest: &str) -> Ordering {
    parse_semver(current).cmp(&parse_semver(latest))
}

pub fn is_trusted_release_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed != raw || !trimmed.starts_with(TRUSTED_DOWNLOAD_PREFIX) {
        return false;
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let Ok(u) = url::Url::parse(trimmed) else {
        return false;
    };
    u.scheme() == "https"
        && u.host_str() == Some("github.com")
        && u.username().is_empty()
        && u.password().is_none()
        && u.path().starts_with("/detonnn/Nuvora/releases/download/")
}

pub fn pick_windows_installer_asset(release: &Value) -> Option<(String, String)> {
    let assets = release.get("assets")?.as_array()?;
    let mut fallback = None;
    for asset in assets {
        let name = asset.get("name")?.as_str()?.trim();
        let url = asset.get("browser_download_url")?.as_str()?.trim();
        if !is_trusted_release_url(url) {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".exe") {
            continue;
        }
        if lower == "nuvora-setup-x64.exe" || lower.contains("setup") {
            return Some((name.to_string(), url.to_string()));
        }
        if fallback.is_none() {
            fallback = Some((name.to_string(), url.to_string()));
        }
    }
    fallback
}

pub fn check_latest_release(current_version: &str) -> UpdateCheckResult {
    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            return UpdateCheckResult {
                ok: false,
                available: false,
                current_version: current_version.to_string(),
                latest_version: None,
                tag: None,
                asset_name: None,
                asset_url: None,
                release_url: None,
                error: Some(format!("Could not start update runtime: {e}")),
            };
        }
    };

    let fetch_res = rt.block_on(async {
        let ac = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent(format!("Nuvora/{current_version}"))
            .build()
            .map_err(|e| format!("Could not initialize HTTP client: {e}"))?;
        let resp = ac
            .get(RELEASES_LATEST_API)
            .header("Accept", "application/vnd.github+json")
            .send()
            .await
            .map_err(|e| format!("Could not reach update server: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Update server returned HTTP {}.", resp.status()));
        }
        resp.json::<Value>()
            .await
            .map_err(|e| format!("Invalid update response: {e}"))
    });

    match fetch_res {
        Ok(json) => {
            let tag = json
                .get("tag_name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_string();
            let latest = tag.trim_start_matches(['v', 'V']).to_string();
            let release_url = json
                .get("html_url")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let (asset_name, asset_url) = match pick_windows_installer_asset(&json) {
                Some((n, u)) => (Some(n), Some(u)),
                None => (None, None),
            };
            let available = !latest.is_empty()
                && compare_semver(current_version, &latest) == Ordering::Less
                && asset_url.is_some();
            UpdateCheckResult {
                ok: true,
                available,
                current_version: current_version.to_string(),
                latest_version: (!latest.is_empty()).then_some(latest),
                tag: (!tag.is_empty()).then_some(tag),
                asset_name,
                asset_url,
                release_url,
                error: None,
            }
        }
        Err(err) => UpdateCheckResult {
            ok: false,
            available: false,
            current_version: current_version.to_string(),
            latest_version: None,
            tag: None,
            asset_name: None,
            asset_url: None,
            release_url: None,
            error: Some(err),
        },
    }
}

pub fn download_and_launch_installer(url: &str, asset_name: &str) -> Result<PathBuf, String> {
    if !is_trusted_release_url(url) {
        return Err("Refusing to download update from an untrusted URL.".to_string());
    }
    let safe_name = crate::downloads::sanitize_file_name(asset_name);
    if !safe_name.to_ascii_lowercase().ends_with(".exe") {
        return Err("Update asset must be a Windows installer (.exe).".to_string());
    }
    let dir = std::env::temp_dir().join("nuvora_update");
    std::fs::create_dir_all(&dir).map_err(|e| format!("Could not prepare update folder: {e}"))?;
    let target = dir.join(&safe_name);

    let rt = tokio::runtime::Runtime::new()
        .map_err(|e| format!("Could not start download runtime: {e}"))?;
    let bytes = rt.block_on(async {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(180))
            .user_agent(format!("Nuvora/{}", env!("CARGO_PKG_VERSION")))
            .build()
            .map_err(|e| format!("Could not initialize HTTP client: {e}"))?;
        let resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("Update download failed: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("Update download returned HTTP {}.", resp.status()));
        }
        resp.bytes()
            .await
            .map_err(|e| format!("Could not read update package: {e}"))
    })?;

    if bytes.is_empty() {
        return Err("Downloaded update package was empty.".to_string());
    }
    std::fs::write(&target, &bytes).map_err(|e| format!("Could not save update package: {e}"))?;

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new(&target)
            .args([
                "/SILENT",
                "/CLOSEAPPLICATIONS",
                "/RESTARTAPPLICATIONS",
            ])
            .spawn()
            .map_err(|e| format!("Could not launch update installer: {e}"))?;
    }
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn compares_semver_cleanly() {
        assert_eq!(compare_semver("1.2.3", "1.2.4"), Ordering::Less);
        assert_eq!(compare_semver("v1.2.3", "1.2.3"), Ordering::Equal);
        assert_eq!(compare_semver("1.3.0", "1.2.9"), Ordering::Greater);
        assert_eq!(compare_semver("1.2.3", "2.0.0"), Ordering::Less);
    }

    #[test]
    fn enforces_trusted_release_download_urls() {
        assert!(is_trusted_release_url(
            "https://github.com/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-Setup-x64.exe"
        ));
        assert!(!is_trusted_release_url(
            "http://github.com/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-Setup-x64.exe"
        ));
        assert!(!is_trusted_release_url(
            "https://evil.example/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-Setup-x64.exe"
        ));
        assert!(!is_trusted_release_url(
            "https://user@github.com/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-Setup-x64.exe"
        ));
    }

    #[test]
    fn selects_windows_setup_installer_asset() {
        let release = json!({
            "assets": [
                {
                    "name": "Nuvora-Portable-x64.zip",
                    "browser_download_url": "https://github.com/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-Portable-x64.zip"
                },
                {
                    "name": "Nuvora-Setup-x64.exe",
                    "browser_download_url": "https://github.com/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-Setup-x64.exe"
                },
                {
                    "name": "evil.exe",
                    "browser_download_url": "https://evil.example/evil.exe"
                }
            ]
        });
        let picked = pick_windows_installer_asset(&release);
        assert_eq!(
            picked,
            Some((
                "Nuvora-Setup-x64.exe".to_string(),
                "https://github.com/detonnn/Nuvora/releases/download/v1.2.4/Nuvora-Setup-x64.exe".to_string()
            ))
        );
    }
}
