use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc() -> Option<PathBuf> {
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some(PathBuf::from("rc.exe"));
    }
    let kits = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut candidates: Vec<PathBuf> = fs::read_dir(kits)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path().join("x64").join("rc.exe"))
        .filter(|p| p.exists())
        .collect();
    candidates.sort();
    candidates.pop()
}

fn main() {
    println!("cargo:rerun-if-changed=ui/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Ok(out_dir) = env::var("OUT_DIR").map(PathBuf::from) else { return };
    let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR").map(PathBuf::from) else { return };
    let ico_path = manifest_dir.join("ui").join("icon.ico");
    if !ico_path.exists() {
        return;
    }
    let Some(rc) = find_rc() else { return };

    let rc_file = out_dir.join("nuvora_icon.rc");
    let res_file = out_dir.join("nuvora_icon.res");
    let escaped_ico = ico_path.to_string_lossy().replace('\\', "\\\\");
    if fs::write(&rc_file, format!("1 ICON \"{escaped_ico}\"\n")).is_err() {
        return;
    }
    let status = Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&res_file)
        .arg(&rc_file)
        .status();
    if matches!(status, Ok(s) if s.success()) && res_file.exists() {
        println!("cargo:rustc-link-arg-bins={}", res_file.display());
    }
}
