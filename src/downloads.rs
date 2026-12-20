//! Native Desktop download helpers: safe filenames, duplicate naming, and Windows file actions.
use std::path::{Path, PathBuf};

pub fn default_downloads_dir() -> PathBuf {
    if let Some(profile) = std::env::var_os("USERPROFILE") {
        let p = PathBuf::from(profile);
        if !p.as_os_str().is_empty() {
            return p.join("Downloads");
        }
    }
    if let Some(home) = std::env::var_os("HOME") {
        let p = PathBuf::from(home);
        if !p.as_os_str().is_empty() {
            return p.join("Downloads");
        }
    }
    std::env::current_dir()
        .map(|d| d.join("Downloads"))
        .unwrap_or_else(|_| PathBuf::from("Downloads"))
}

pub fn resolve_downloads_dir(configured: &str) -> PathBuf {
    let trimmed = configured.trim();
    if trimmed.is_empty() {
        default_downloads_dir()
    } else {
        PathBuf::from(trimmed)
    }
}

pub fn sanitize_file_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let filtered: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        .collect();
    let trimmed = filtered.trim().trim_end_matches(['.', ' ']).to_string();
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "download".to_string()
    } else {
        trimmed
    }
}

fn is_taken(path: &Path, reserved: &[PathBuf]) -> bool {
    if path.exists() {
        return true;
    }
    let key = path.to_string_lossy().to_ascii_lowercase();
    reserved
        .iter()
        .any(|p| p.to_string_lossy().to_ascii_lowercase() == key)
}

#[cfg(test)]
pub fn unique_download_path(dir: &Path, file_name: &str) -> PathBuf {
    unique_download_path_avoiding(dir, file_name, &[])
}

pub fn unique_download_path_avoiding(dir: &Path, file_name: &str, reserved: &[PathBuf]) -> PathBuf {
    let name = sanitize_file_name(file_name);
    let candidate = dir.join(&name);
    if !is_taken(&candidate, reserved) {
        return candidate;
    }
    let path = Path::new(&name);
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "download".to_string());
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().into_owned())
        .filter(|e| !e.is_empty());
    for index in 1..10_000u32 {
        let next_name = match &ext {
            Some(ext) => format!("{stem} ({index}).{ext}"),
            None => format!("{stem} ({index})"),
        };
        let next = dir.join(next_name);
        if !is_taken(&next, reserved) {
            return next;
        }
    }
    dir.join(format!("{stem} ({})", std::process::id()))
}

/// Windows executable, script, shortcut, installer, and shell-action formats that must
/// never be launched without an explicit confirmation.
///
/// This is a conservative deny-list, not an allow-list: unknown executable/script
/// extensions or renamed binaries may not be detected, so upgrades should expand this
/// list rather than relying on it as the only check before launching a file.
pub const EXECUTABLE_EXTENSIONS: &[&str] = &[
    "exe", "com", "scr", "pif", "msi", "msp", "mst", "msix", "msixbundle", "appx", "appxbundle",
    "appref-ms", "application", "xbap", "bat", "cmd", "ps1", "psm1", "psd1", "ps1xml", "pssc",
    "psrc", "cdxml", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta", "lnk", "url", "scf", "msc",
    "cpl", "reg", "inf", "jar", "diagcab", "settingcontent-ms", "searchconnector-ms", "search-ms",
];

pub fn is_executable_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| {
            let lower = e.to_ascii_lowercase();
            EXECUTABLE_EXTENSIONS.iter().any(|ext| *ext == lower)
        })
        .unwrap_or(false)
}

pub fn explorer_select_arg(path: &Path) -> String {
    format!("/select,\"{}\"", path.to_string_lossy())
}

fn validate_absolute(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("Saved download path is not an absolute path.".to_string());
    }
    Ok(())
}

#[cfg(target_os = "windows")]
pub fn open_file(path: &Path) -> Result<(), String> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    validate_absolute(path)?;
    if !path.is_file() {
        return Err("File no longer exists at its saved location.".to_string());
    }
    let operation = HSTRING::from("open");
    let file = HSTRING::from(path.to_string_lossy().as_ref());
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            PCWSTR(file.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // ShellExecuteW returns a value > 32 on success.
    if result.0 as isize <= 32 {
        Err("Windows could not open this file with its default app.".to_string())
    } else {
        Ok(())
    }
}

#[cfg(not(target_os = "windows"))]
pub fn open_file(path: &Path) -> Result<(), String> {
    validate_absolute(path)?;
    if !path.is_file() {
        return Err("File no longer exists at its saved location.".to_string());
    }
    Err("Opening files is only supported on Windows.".to_string())
}

#[cfg(target_os = "windows")]
pub fn show_in_folder(path: &Path) -> Result<(), String> {
    validate_absolute(path)?;
    if !path.exists() {
        return Err("File no longer exists at its saved location.".to_string());
    }
    if path.is_file() {
        use std::os::windows::process::CommandExt;
        let mut command = std::process::Command::new("explorer.exe");
        command.raw_arg(explorer_select_arg(path));
        command
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open Explorer: {e}"))
    } else {
        open_folder(path)
    }
}

#[cfg(not(target_os = "windows"))]
pub fn show_in_folder(_path: &Path) -> Result<(), String> {
    Err("Showing files in Explorer is only supported on Windows.".to_string())
}

pub fn open_folder(dir: &Path) -> Result<(), String> {
    if dir.as_os_str().is_empty() || !dir.is_absolute() {
        return Err("Download folder path must be absolute.".to_string());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("Could not prepare download folder: {e}"))?;
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer.exe")
            .arg(dir)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Could not open Downloads folder: {e}"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("Opening folders is only supported on Windows.".to_string())
    }
}

pub fn delete_file(path: &Path) -> Result<(), String> {
    validate_absolute(path)?;
    if !path.exists() {
        return Err("File no longer exists at its saved location.".to_string());
    }
    if !path.is_file() {
        return Err("Refusing to delete a path that is not a regular file.".to_string());
    }
    std::fs::remove_file(path).map_err(|e| format!("Could not delete file: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "nuvora_downloads_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn sanitizes_names_and_avoids_duplicate_files() {
        assert_eq!(sanitize_file_name("../../evil.exe"), "evil.exe");
        assert_eq!(sanitize_file_name("bad:name?.txt"), "badname.txt");
        assert_eq!(sanitize_file_name(".."), "download");
        let dir = temp_dir("unique");
        let first = unique_download_path(&dir, "report.pdf");
        assert_eq!(first.file_name().unwrap(), "report.pdf");
        std::fs::write(&first, b"a").unwrap();
        let second = unique_download_path(&dir, "report.pdf");
        assert_eq!(second.file_name().unwrap(), "report (1).pdf");
        std::fs::write(&second, b"b").unwrap();
        let third = unique_download_path(&dir, "report.pdf");
        assert_eq!(third.file_name().unwrap(), "report (2).pdf");
        let no_ext = unique_download_path(&dir, "README");
        assert_eq!(no_ext.file_name().unwrap(), "README");
        std::fs::write(&no_ext, b"r").unwrap();
        assert_eq!(
            unique_download_path(&dir, "README").file_name().unwrap(),
            "README (1)"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn avoids_paths_reserved_by_concurrent_downloads() {
        let dir = temp_dir("reserved");
        let first = unique_download_path_avoiding(&dir, "setup.exe", &[]);
        assert_eq!(first.file_name().unwrap(), "setup.exe");
        let second = unique_download_path_avoiding(&dir, "setup.exe", &[first.clone()]);
        assert_eq!(second.file_name().unwrap(), "setup (1).exe");
        // Case-insensitive on Windows-style paths.
        let weird = dir.join("SETUP.EXE");
        let third = unique_download_path_avoiding(&dir, "setup.exe", &[weird]);
        assert_eq!(third.file_name().unwrap(), "setup (1).exe");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn detects_executable_extensions_case_insensitively() {
        assert!(is_executable_file(Path::new("C:\\Downloads\\setup.EXE")));
        assert!(is_executable_file(Path::new("C:\\Downloads\\installer.msi")));
        assert!(is_executable_file(Path::new("C:\\Downloads\\run.bat")));
        assert!(is_executable_file(Path::new("C:\\Downloads\\script.ps1")));
        assert!(!is_executable_file(Path::new("C:\\Downloads\\report.pdf")));
        assert!(!is_executable_file(Path::new("C:\\Downloads\\image.png")));
        assert!(!is_executable_file(Path::new("C:\\Downloads\\archive.zip")));
        assert!(!is_executable_file(Path::new("C:\\Downloads\\noext")));
    }

    #[test]
    fn requires_confirmation_for_script_shortcut_and_shell_action_formats() {
        let required = [
            "lnk", "hta", "wsf", "wsh", "jse", "msc", "cpl", "reg", "pif", "url", "scf",
        ];
        for ext in required {
            assert!(
                is_executable_file(Path::new(&format!("C:\\Downloads\\sample.{ext}"))),
                "required extension .{ext} must require confirmation"
            );
        }
        for ext in EXECUTABLE_EXTENSIONS {
            assert!(
                is_executable_file(Path::new(&format!("C:\\Downloads\\sample.{ext}"))),
                "extension .{ext} must require confirmation"
            );
            assert!(
                is_executable_file(Path::new(&format!("C:\\Downloads\\sample.{}", ext.to_ascii_uppercase()))),
                "extension .{ext} must be detected case-insensitively"
            );
        }
    }

    #[test]
    fn builds_explorer_select_argument_and_validates_paths() {
        assert_eq!(
            explorer_select_arg(Path::new("C:\\Users\\A B\\Downloads\\file.txt")),
            "/select,\"C:\\Users\\A B\\Downloads\\file.txt\""
        );
        let dir = temp_dir("delete");
        let file = dir.join("sample.bin");
        std::fs::write(&file, b"data").unwrap();
        let missing = dir.join("missing.bin");
        assert!(open_file(&missing).is_err());
        assert!(show_in_folder(&missing).is_err());
        assert!(delete_file(&dir).is_err());
        assert!(delete_file(&missing).is_err());
        // PDFs, images, and archives do not require executable confirmation.
        for safe in ["report.pdf", "photo.png", "archive.zip"] {
            assert!(!is_executable_file(Path::new(safe)));
        }
        assert!(delete_file(&file).is_ok());
        assert!(!file.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn resolves_custom_or_default_download_location() {
        assert_eq!(
            resolve_downloads_dir("  C:\\Custom\\Downloads  "),
            PathBuf::from("C:\\Custom\\Downloads")
        );
        assert!(resolve_downloads_dir("").ends_with("Downloads"));
    }
}
