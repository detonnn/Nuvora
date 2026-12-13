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

fn build_frontend(manifest_dir: &Path) {
    println!("cargo:rerun-if-changed=frontend/src");
    println!("cargo:rerun-if-changed=frontend/index.html");
    println!("cargo:rerun-if-changed=frontend/package.json");
    println!("cargo:rerun-if-changed=frontend/tsconfig.json");
    println!("cargo:rerun-if-changed=frontend/vite.config.ts");

    if env::var("NUVORA_SKIP_FRONTEND_BUILD").as_deref() == Ok("1") {
        return;
    }

    let fe_dir = manifest_dir.join("frontend");
    if !fe_dir.join("package.json").exists() {
        return;
    }

    let npm_bin = if cfg!(windows) { "npm.cmd" } else { "npm" };

    if !fe_dir.join("node_modules").exists() {
        let status = Command::new(npm_bin)
            .args(["install", "--no-audit", "--no-fund"])
            .current_dir(&fe_dir)
            .status()
            .expect("Failed to run `npm install` in frontend/. Ensure Node.js is installed.");
        assert!(status.success(), "`npm install` in frontend/ failed");
    }

    let status = Command::new(npm_bin)
        .args(["run", "build"])
        .current_dir(&fe_dir)
        .status()
        .expect("Failed to run `npm run build` in frontend/. Ensure Node.js is installed.");
    assert!(status.success(), "Frontend React/TypeScript build (`npm run build`) failed");
}

fn embed_windows_icon(manifest_dir: &Path) {
    println!("cargo:rerun-if-changed=ui/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Ok(out_dir) = env::var("OUT_DIR").map(PathBuf::from) else { return };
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

fn main() {
    let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR").map(PathBuf::from) else { return };
    build_frontend(&manifest_dir);
    embed_windows_icon(&manifest_dir);
}
