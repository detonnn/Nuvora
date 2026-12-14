#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adblock;
mod browser;
mod privacy;
mod storage;

const WEBVIEW2_DOWNLOAD_URL: &str = "https://developer.microsoft.com/microsoft-edge/webview2/";

fn detect_webview2_version() -> Result<String, String> {
    match wry::webview_version() {
        Ok(ver) if !ver.trim().is_empty() && ver.trim() != "0.0.0.0" => Ok(ver),
        Ok(_) => Err("WebView2 Runtime reported an empty or invalid version.".to_string()),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(target_os = "windows")]
fn show_missing_webview2_dialog() {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_ICONWARNING, MB_SETFOREGROUND, MB_YESNO,
    };

    let title = HSTRING::from("Nuvora — Microsoft Edge WebView2 Required");
    let body = HSTRING::from(
        "Microsoft Edge WebView2 Runtime is required to run Nuvora, \
         but it was not detected on this Windows system.\n\n\
         Would you like to open Microsoft's official WebView2 download page now?\n\
         (https://developer.microsoft.com/microsoft-edge/webview2/)",
    );

    let choice = unsafe {
        MessageBoxW(
            Some(HWND::default()),
            &body,
            &title,
            MB_ICONWARNING | MB_YESNO | MB_SETFOREGROUND,
        )
    };
    if choice == IDYES {
        let _ = std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", WEBVIEW2_DOWNLOAD_URL])
            .spawn();
    }
}

#[cfg(target_os = "windows")]
fn show_fatal_error_dialog(err_msg: &str) {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONERROR, MB_OK, MB_SETFOREGROUND,
    };

    let title = HSTRING::from("Nuvora — Startup Error");
    let body = HSTRING::from(format!("Nuvora failed to start:\n\n{err_msg}"));
    unsafe {
        let _ = MessageBoxW(
            Some(HWND::default()),
            &body,
            &title,
            MB_ICONERROR | MB_OK | MB_SETFOREGROUND,
        );
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("Nuvora {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--check-webview2") {
        match detect_webview2_version() {
            Ok(ver) => {
                println!("WebView2 Runtime OK: {ver}");
                return;
            }
            Err(err) => {
                eprintln!("WebView2 Runtime MISSING: {err}");
                std::process::exit(1);
            }
        }
    }

    if let Err(err) = detect_webview2_version() {
        eprintln!("fatal: Microsoft Edge WebView2 Runtime is not installed ({err})");
        #[cfg(target_os = "windows")]
        if std::env::var("NUVORA_SMOKE_TEST").as_deref() != Ok("1") {
            show_missing_webview2_dialog();
        }
        std::process::exit(1);
    }

    if let Err(e) = browser::run() {
        let msg = e.to_string();
        eprintln!("fatal: {msg}");
        #[cfg(target_os = "windows")]
        if std::env::var("NUVORA_SMOKE_TEST").as_deref() != Ok("1") {
            show_fatal_error_dialog(&msg);
        }
        std::process::exit(1);
    }
}
