//! Browser Data Importer & Windows Default Browser Registration:
//! - Auto-detects installed Chromium-family browsers (Chrome, Edge, Brave, Vivaldi, Opera, Opera GX)
//! - Imports Bookmarks (JSON) and recent History (SQLite snapshot, safe even when source browser is running)
//! - Imports standard Netscape `bookmarks.html` exports (Firefox, Safari, Edge, Chrome)
//! - Registers Nuvora under `HKCU` as an official Windows Default Browser candidate and opens Default Apps settings.
use crate::storage::Storage;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct DetectedBrowser {
    pub id: String,
    pub name: String,
    pub profile: String,
    pub bookmarks_count: usize,
    pub has_history: bool,
    #[serde(skip)]
    pub bookmarks_path: PathBuf,
    #[serde(skip)]
    pub history_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportResult {
    pub ok: bool,
    pub source_name: String,
    pub bookmarks_imported: usize,
    pub history_imported: usize,
}

#[derive(Debug, Deserialize)]
pub struct ImportRequest {
    pub browser_id: String,
    #[serde(default = "default_true")]
    pub import_history: bool,
}

fn default_true() -> bool {
    true
}

fn candidate_browser_roots() -> Vec<(&'static str, &'static str, PathBuf, bool)> {
    let mut out = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
        out.push(("chrome", "Google Chrome", local.join(r"Google\Chrome\User Data"), true));
        out.push(("edge", "Microsoft Edge", local.join(r"Microsoft\Edge\User Data"), true));
        out.push((
            "brave",
            "Brave Browser",
            local.join(r"BraveSoftware\Brave-Browser\User Data"),
            true,
        ));
        out.push(("vivaldi", "Vivaldi", local.join(r"Vivaldi\User Data"), true));
    }
    if let Some(roaming) = std::env::var_os("APPDATA").map(PathBuf::from) {
        out.push(("opera", "Opera", roaming.join(r"Opera Software\Opera Stable"), false));
        out.push((
            "operagx",
            "Opera GX",
            roaming.join(r"Opera Software\Opera GX Stable"),
            false,
        ));
    }
    out
}

fn collect_bookmarks_from_json_value(node: &Value, acc: &mut Vec<(String, String)>) {
    let Some(obj) = node.as_object() else {
        return;
    };
    if obj.get("type").and_then(Value::as_str) == Some("url") {
        if let Some(url) = obj.get("url").and_then(Value::as_str) {
            let trimmed = url.trim();
            if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
                let name = obj
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or(trimmed)
                    .trim();
                acc.push((
                    trimmed.to_string(),
                    if name.is_empty() {
                        trimmed.to_string()
                    } else {
                        name.to_string()
                    },
                ));
            }
        }
    }
    if let Some(children) = obj.get("children").and_then(Value::as_array) {
        for child in children {
            collect_bookmarks_from_json_value(child, acc);
        }
    }
}

pub fn parse_chromium_bookmarks_json(raw_json: &str) -> Vec<(String, String)> {
    let Ok(val) = serde_json::from_str::<Value>(raw_json) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(roots) = val.get("roots").and_then(Value::as_object) {
        for (_k, root_node) in roots {
            collect_bookmarks_from_json_value(root_node, &mut out);
        }
    }
    out
}

pub fn detect_installed_browsers() -> Vec<DetectedBrowser> {
    let mut detected = Vec::new();
    for (base_id, display_name, user_data_dir, multi_profile) in candidate_browser_roots() {
        if !user_data_dir.exists() {
            continue;
        }
        let profile_dirs: Vec<(String, PathBuf)> = if multi_profile {
            let mut dirs = vec![("Default".to_string(), user_data_dir.join("Default"))];
            for idx in 1..=5 {
                let p_name = format!("Profile {idx}");
                dirs.push((p_name.clone(), user_data_dir.join(p_name)));
            }
            dirs
        } else {
            vec![("Default".to_string(), user_data_dir)]
        };

        for (prof_label, prof_dir) in profile_dirs {
            let bm_path = prof_dir.join("Bookmarks");
            let hist_path = prof_dir.join("History");
            let has_bm = bm_path.is_file();
            let has_hist = hist_path.is_file();
            if !has_bm && !has_hist {
                continue;
            }
            let bm_count = if has_bm {
                std::fs::read_to_string(&bm_path)
                    .map(|s| parse_chromium_bookmarks_json(&s).len())
                    .unwrap_or(0)
            } else {
                0
            };
            let slug_prof = prof_label.to_ascii_lowercase().replace(' ', "_");
            detected.push(DetectedBrowser {
                id: format!("{base_id}:{slug_prof}"),
                name: display_name.to_string(),
                profile: prof_label,
                bookmarks_count: bm_count,
                has_history: has_hist,
                bookmarks_path: bm_path,
                history_path: has_hist.then_some(hist_path),
            });
        }
    }
    detected
}

fn import_chromium_history_snapshot(history_file: &Path, storage: &Storage) -> usize {
    let tmp_copy = std::env::temp_dir().join(format!(
        "nuvora_hist_import_{}_{}.sqlite",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    if std::fs::copy(history_file, &tmp_copy).is_err() {
        return 0;
    }

    let mut count = 0usize;
    if let Ok(conn) = Connection::open(&tmp_copy) {
        if let Ok(mut stmt) = conn.prepare(
            "SELECT url, title FROM urls WHERE url LIKE 'http%' ORDER BY last_visit_time DESC LIMIT 120",
        ) {
            if let Ok(rows) = stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                ))
            }) {
                let items: Vec<(String, String)> = rows.filter_map(Result::ok).collect();
                for (url, title) in items.into_iter().rev() {
                    if storage.add_history(&url, &title).is_ok() {
                        count += 1;
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_file(&tmp_copy);
    count
}

pub fn import_from_detected_browser(
    browser_id: &str,
    import_history: bool,
    storage: &Storage,
) -> Result<ImportResult, String> {
    let browsers = detect_installed_browsers();
    let Some(target) = browsers.into_iter().find(|b| b.id == browser_id) else {
        return Err(format!("Browser profile '{browser_id}' was not found on this system."));
    };

    let mut bm_imported = 0usize;
    if target.bookmarks_path.is_file() {
        if let Ok(raw) = std::fs::read_to_string(&target.bookmarks_path) {
            for (url, title) in parse_chromium_bookmarks_json(&raw) {
                if storage.insert_bookmark_if_new(&url, &title) {
                    bm_imported += 1;
                }
            }
        }
    }

    let hist_imported = if import_history {
        target
            .history_path
            .as_deref()
            .map(|p| import_chromium_history_snapshot(p, storage))
            .unwrap_or(0)
    } else {
        0
    };

    Ok(ImportResult {
        ok: true,
        source_name: format!("{} ({})", target.name, target.profile),
        bookmarks_imported: bm_imported,
        history_imported: hist_imported,
    })
}

/// Parses standard Netscape Bookmark HTML files (`<DT><A HREF="https://...">Title</A>`).
pub fn parse_netscape_bookmarks_html(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut cursor = 0usize;

    while let Some(a_rel) = lower[cursor..].find("<a ") {
        let a_start = cursor + a_rel;
        let Some(tag_end_rel) = lower[a_start..].find('>') else {
            break;
        };
        let tag_end = a_start + tag_end_rel;
        let open_tag = &html[a_start..=tag_end];
        let open_tag_low = &lower[a_start..=tag_end];

        if let Some(href_pos) = open_tag_low.find("href=") {
            let after_href = &open_tag[href_pos + 5..].trim_start();
            let quote = after_href.chars().next().unwrap_or('"');
            if quote == '"' || quote == '\'' {
                if let Some(end_q) = after_href[1..].find(quote) {
                    let url = after_href[1..1 + end_q].trim();
                    let content_start = tag_end + 1;
                    if let Some(close_rel) = lower[content_start..].find("</a>") {
                        let raw_title = html[content_start..content_start + close_rel].trim();
                        if url.starts_with("http://") || url.starts_with("https://") {
                            let clean_title = raw_title
                                .replace("&amp;", "&")
                                .replace("&lt;", "<")
                                .replace("&gt;", ">")
                                .replace("&quot;", "\"")
                                .replace("&#39;", "'");
                            out.push((
                                url.to_string(),
                                if clean_title.is_empty() {
                                    url.to_string()
                                } else {
                                    clean_title
                                },
                            ));
                        }
                        cursor = content_start + close_rel + 4;
                        continue;
                    }
                }
            }
        }
        cursor = tag_end + 1;
    }
    out
}

pub fn import_from_html_string(html: &str, storage: &Storage) -> ImportResult {
    let mut bm_imported = 0usize;
    for (url, title) in parse_netscape_bookmarks_html(html) {
        if storage.insert_bookmark_if_new(&url, &title) {
            bm_imported += 1;
        }
    }
    ImportResult {
        ok: true,
        source_name: "Bookmarks HTML File".to_string(),
        bookmarks_imported: bm_imported,
        history_imported: 0,
    }
}

#[cfg(target_os = "windows")]
fn set_hkcu_str(subkey: &str, value_name: &str, data: &str) -> Result<(), String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, REG_SZ,
    };

    let subkey_h = HSTRING::from(subkey);
    let val_h = HSTRING::from(value_name);
    let mut wide: Vec<u16> = data.encode_utf16().collect();
    wide.push(0);
    let byte_slice =
        unsafe { std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2) };

    unsafe {
        let mut hkey = HKEY::default();
        let status = RegCreateKeyW(HKEY_CURRENT_USER, &subkey_h, &mut hkey);
        if status.is_err() {
            return Err(format!("RegCreateKeyW failed on {subkey}"));
        }
        let name_ptr = if value_name.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(val_h.as_ptr())
        };
        let res = RegSetValueExW(hkey, name_ptr, Some(0), REG_SZ, Some(byte_slice));
        let _ = RegCloseKey(hkey);
        if res.is_err() {
            return Err(format!("RegSetValueExW failed on {subkey}\\{value_name}"));
        }
    }
    Ok(())
}

/// Registers Nuvora in `HKCU` as a Windows Default Web Browser (HTTP, HTTPS, .htm, .html)
/// without needing administrator UAC elevation, then deep-links directly into Windows Default Apps.
pub fn register_and_open_default_browser_settings() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let exe = std::env::current_exe()
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .to_string();
        let open_cmd = format!("\"{exe}\" \"%1\"");
        let icon_spec = format!("\"{exe}\",0");

        // 1. ProgID for HTTP/HTTPS & HTML documents
        set_hkcu_str(r"Software\Classes\NuvoraHTML", "", "Nuvora Web Document")?;
        set_hkcu_str(r"Software\Classes\NuvoraHTML", "FriendlyTypeName", "Nuvora Web Document")?;
        set_hkcu_str(r"Software\Classes\NuvoraHTML\DefaultIcon", "", &icon_spec)?;
        set_hkcu_str(r"Software\Classes\NuvoraHTML\shell\open\command", "", &open_cmd)?;

        // 2. StartMenuInternet & Capabilities registration
        let base = r"Software\Clients\StartMenuInternet\Nuvora";
        set_hkcu_str(base, "", "Nuvora")?;
        set_hkcu_str(&format!(r"{base}\DefaultIcon"), "", &icon_spec)?;
        set_hkcu_str(&format!(r"{base}\shell\open\command"), "", &open_cmd)?;

        let cap = format!(r"{base}\Capabilities");
        set_hkcu_str(&cap, "ApplicationName", "Nuvora")?;
        set_hkcu_str(
            &cap,
            "ApplicationDescription",
            "Nuvora — Explore Beyond. Fast, private modern desktop browser.",
        )?;
        set_hkcu_str(&cap, "ApplicationIcon", &icon_spec)?;
        set_hkcu_str(&format!(r"{cap}\URLAssociations"), "http", "NuvoraHTML")?;
        set_hkcu_str(&format!(r"{cap}\URLAssociations"), "https", "NuvoraHTML")?;
        set_hkcu_str(&format!(r"{cap}\FileAssociations"), ".htm", "NuvoraHTML")?;
        set_hkcu_str(&format!(r"{cap}\FileAssociations"), ".html", "NuvoraHTML")?;

        // 3. RegisteredApplications entry so Nuvora appears in Windows 10/11 Default Apps
        set_hkcu_str(
            r"Software\RegisteredApplications",
            "Nuvora",
            r"Software\Clients\StartMenuInternet\Nuvora\Capabilities",
        )?;

        // 4. Open Windows Default Apps deep-linked directly to Nuvora
        let _ = std::process::Command::new("explorer.exe")
            .arg("ms-settings:defaultapps?registeredAppUser=Nuvora")
            .spawn();
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chromium_bookmarks_and_html_exports() {
        let sample_json = r#"{
            "roots": {
                "bookmark_bar": {
                    "children": [
                        { "type": "url", "name": "Rust Lang", "url": "https://www.rust-lang.org/" },
                        {
                            "type": "folder",
                            "name": "Dev",
                            "children": [
                                { "type": "url", "name": "Nuvora Repo", "url": "https://github.com/detonnn/Nuvora" }
                            ]
                        }
                    ]
                }
            }
        }"#;
        let parsed = parse_chromium_bookmarks_json(sample_json);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].1, "Rust Lang");
        assert_eq!(parsed[1].0, "https://github.com/detonnn/Nuvora");

        let sample_html = r#"<!DOCTYPE NETSCAPE-Bookmark-file-1>
        <DL><p>
            <DT><A HREF="https://news.ycombinator.com/" ADD_DATE="1">Hacker &amp; News</A>
            <DT><A HREF="https://developer.mozilla.org/">MDN Docs</A>
        </DL><p>"#;
        let html_parsed = parse_netscape_bookmarks_html(sample_html);
        assert_eq!(html_parsed.len(), 2);
        assert_eq!(html_parsed[0].1, "Hacker & News");
        assert_eq!(html_parsed[1].0, "https://developer.mozilla.org/");
    }
}
