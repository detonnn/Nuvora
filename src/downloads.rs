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

/// Validates that a download record is safe and eligible for native OS drag-and-drop.
/// Only completed, absolute, existing regular files are permitted.
pub fn validate_draggable_download(status: &str, path: &Path) -> Result<PathBuf, String> {
    if status != "completed" {
        return Err("Only completed downloads can be dragged.".to_string());
    }
    validate_absolute(path)?;
    if !path.is_file() {
        return Err("File no longer exists at its saved location.".to_string());
    }
    Ok(path.to_path_buf())
}

static DRAG_IN_PROGRESS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

struct DragGuard;

impl DragGuard {
    fn try_acquire() -> Option<Self> {
        DRAG_IN_PROGRESS
            .compare_exchange(
                false,
                true,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            )
            .ok()
            .map(|_| Self)
    }
}

impl Drop for DragGuard {
    fn drop(&mut self) {
        DRAG_IN_PROGRESS.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

#[cfg(target_os = "windows")]
mod ole_drag {
    use windows::core as windows_core;
    use windows::Win32::System::Ole::IDropSource;

    #[windows_core::implement(IDropSource)]
    pub struct CopyOnlyDropSource;

    impl windows::Win32::System::Ole::IDropSource_Impl for CopyOnlyDropSource_Impl {
        fn QueryContinueDrag(
            &self,
            fescapepressed: windows_core::BOOL,
            grfkeystate: windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS,
        ) -> windows_core::HRESULT {
            use windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, S_OK};
            use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};

            if fescapepressed.as_bool() {
                DRAGDROP_S_CANCEL
            } else if (grfkeystate & MK_LBUTTON) == MODIFIERKEYS_FLAGS(0) {
                DRAGDROP_S_DROP
            } else {
                S_OK
            }
        }

        fn GiveFeedback(
            &self,
            _dweffect: windows::Win32::System::Ole::DROPEFFECT,
        ) -> windows_core::HRESULT {
            windows::Win32::Foundation::DRAGDROP_S_USEDEFAULTCURSORS
        }
    }
}

/// Initiates a real native Windows OLE drag-and-drop operation (`IDataObject` with `CF_HDROP`
/// supplied by the Windows Shell for full Unicode + space support) using `DROPEFFECT_COPY` so
/// the source file is always preserved. Must be invoked on the main STA UI thread.
#[cfg(target_os = "windows")]
pub fn start_file_drag(path: &Path) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{
        DoDragDrop, IDropSource, OleInitialize, OleUninitialize, DROPEFFECT, DROPEFFECT_COPY,
    };
    use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName};

    validate_absolute(path)?;
    if !path.is_file() {
        return Err("File no longer exists at its saved location.".to_string());
    }
    let Some(_guard) = DragGuard::try_acquire() else {
        return Err("Another drag operation is already in progress.".to_string());
    };

    unsafe {
        let should_uninit = OleInitialize(None).is_ok();
        let res = (|| -> Result<(), String> {
            let parsing_name = HSTRING::from(path.to_string_lossy().as_ref());
            let item: IShellItem = SHCreateItemFromParsingName(&parsing_name, None)
                .map_err(|e| format!("Could not resolve file for drag-and-drop: {e}"))?;
            let data_obj: IDataObject = item
                .BindToHandler(None, &BHID_DataObject)
                .map_err(|e| format!("Could not create drag data object: {e}"))?;
            let drop_source: IDropSource = ole_drag::CopyOnlyDropSource.into();
            let mut effect = DROPEFFECT(0);
            // Copy-only: never allow a target app to move or delete the downloaded file.
            let hr = DoDragDrop(&data_obj, &drop_source, DROPEFFECT_COPY, &mut effect);
            if hr.0 < 0 {
                Err(format!("Drag operation failed (0x{:08x}).", hr.0 as u32))
            } else {
                Ok(())
            }
        })();
        if should_uninit {
            OleUninitialize();
        }
        res
    }
}

#[cfg(not(target_os = "windows"))]
pub fn start_file_drag(path: &Path) -> Result<(), String> {
    validate_absolute(path)?;
    if !path.is_file() {
        return Err("File no longer exists at its saved location.".to_string());
    }
    Err("Native drag-and-drop is only supported on Windows.".to_string())
}

/// Encodes raw top-down 32-bit BGRA pixels into a self-contained BMP byte buffer.
/// Fixes legacy all-zero alpha channels so icons never render invisible.
pub fn encode_bgra_bmp(width: i32, height: i32, bgra: &mut [u8]) -> Option<Vec<u8>> {
    if width <= 0 || height <= 0 {
        return None;
    }
    let expected = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
    if bgra.len() != expected {
        return None;
    }
    let any_alpha = bgra.chunks_exact(4).any(|px| px[3] != 0);
    if !any_alpha {
        for px in bgra.chunks_exact_mut(4) {
            px[3] = 255;
        }
    }
    let file_size = 54u32.checked_add(expected as u32)?;
    let mut out = Vec::with_capacity(file_size as usize);
    // BITMAPFILEHEADER (14 bytes)
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&file_size.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    // BITMAPINFOHEADER (40 bytes, negative height = top-down)
    out.extend_from_slice(&40u32.to_le_bytes());
    out.extend_from_slice(&width.to_le_bytes());
    out.extend_from_slice(&(-height).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&32u16.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(expected as u32).to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(bgra);
    Some(out)
}

/// Extracts the actual native Windows Shell thumbnail (for images, PDFs, videos) or
/// associated/embedded application icon (for EXEs, MSIs, documents, archives, etc.)
/// for a validated local downloaded file. Returns 32-bit BGRA BMP bytes.
#[cfg(target_os = "windows")]
pub fn extract_file_visual_bmp(path: &Path, size: i32) -> Option<Vec<u8>> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::SIZE;
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_RESIZETOFIT,
    };

    if !path.is_absolute() || !path.is_file() {
        return None;
    }
    let clamped = size.clamp(16, 128);
    unsafe {
        let co_hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = co_hr.is_ok();
        let result = (|| -> Option<Vec<u8>> {
            let parsing_name = HSTRING::from(path.to_string_lossy().as_ref());
            let factory: IShellItemImageFactory =
                SHCreateItemFromParsingName(&parsing_name, None).ok()?;
            let hbmp = factory
                .GetImage(SIZE { cx: clamped, cy: clamped }, SIIGBF_RESIZETOFIT)
                .ok()?;

            let out = (|| -> Option<Vec<u8>> {
                let mut bm = BITMAP::default();
                let got = GetObjectW(
                    HGDIOBJ(hbmp.0),
                    std::mem::size_of::<BITMAP>() as i32,
                    Some(&mut bm as *mut _ as *mut _),
                );
                if got == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 {
                    return None;
                }
                let width = bm.bmWidth;
                let height = bm.bmHeight.abs();
                let mut bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: width,
                        biHeight: -height,
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let byte_len = (width as usize).checked_mul(height as usize)?.checked_mul(4)?;
                let mut pixels = vec![0u8; byte_len];
                let hdc = GetDC(None);
                let lines = GetDIBits(
                    hdc,
                    hbmp,
                    0,
                    height as u32,
                    Some(pixels.as_mut_ptr() as *mut _),
                    &mut bmi,
                    DIB_RGB_COLORS,
                );
                let _ = ReleaseDC(None, hdc);
                if lines == 0 {
                    return None;
                }
                encode_bgra_bmp(width, height, &mut pixels)
            })();

            let _ = DeleteObject(HGDIOBJ(hbmp.0));
            out
        })();
        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

#[cfg(not(target_os = "windows"))]
pub fn extract_file_visual_bmp(_path: &Path, _size: i32) -> Option<Vec<u8>> {
    None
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

    #[test]
    fn validates_draggable_downloads_including_unicode_and_spaces() {
        let dir = temp_dir("drag");
        let file = dir.join("résumé report (final).pdf");
        std::fs::write(&file, b"pdf").unwrap();

        assert!(validate_draggable_download("completed", &file).is_ok());
        assert!(validate_draggable_download("running", &file).is_err());
        assert!(validate_draggable_download("pending", &file).is_err());
        assert!(validate_draggable_download("failed", &file).is_err());
        assert!(validate_draggable_download("cancelled", &file).is_err());
        assert!(validate_draggable_download("completed", &dir).is_err());
        assert!(validate_draggable_download("completed", &dir.join("missing.pdf")).is_err());
        assert!(validate_draggable_download("completed", Path::new("relative.pdf")).is_err());

        // Guard prevents concurrent duplicate drag operations and releases on drop.
        let first = DragGuard::try_acquire();
        assert!(first.is_some());
        assert!(DragGuard::try_acquire().is_none());
        drop(first);
        assert!(DragGuard::try_acquire().is_some());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn encodes_bgra_bmp_and_repairs_missing_alpha() {
        let mut pixels = vec![0x10u8, 0x20, 0x30, 0x00, 0x40, 0x50, 0x60, 0x00];
        let bmp = encode_bgra_bmp(2, 1, &mut pixels).expect("valid bmp");
        assert_eq!(&bmp[0..2], b"BM");
        assert_eq!(bmp.len(), 54 + 8);
        // All-zero alpha should be promoted to opaque 255.
        assert_eq!(bmp[54 + 3], 255);
        assert_eq!(bmp[54 + 7], 255);
        // Bad dimensions / buffer length rejected.
        let mut bad = vec![0u8; 4];
        assert!(encode_bgra_bmp(2, 1, &mut bad).is_none());
        assert!(encode_bgra_bmp(0, 1, &mut bad).is_none());
    }
}
