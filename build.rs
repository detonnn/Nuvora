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

fn parse_numeric_version(raw: &str) -> (u16, u16, u16, u16) {
    let clean = raw.trim().trim_start_matches('v');
    let core = clean.split(['-', '+']).next().unwrap_or("1.0.0");
    let mut parts = core.split('.').map(|s| s.parse::<u16>().unwrap_or(0));
    (
        parts.next().unwrap_or(1),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
        parts.next().unwrap_or(0),
    )
}

fn build_frontend(manifest_dir: &Path) {
    println!("cargo:rerun-if-changed=frontend/src");
    println!("cargo:rerun-if-changed=frontend/index.html");
    println!("cargo:rerun-if-changed=frontend/package.json");
    println!("cargo:rerun-if-changed=frontend/tsconfig.json");
    println!("cargo:rerun-if-changed=frontend/vite.config.ts");
    println!("cargo:rerun-if-env-changed=NUVORA_SKIP_FRONTEND_BUILD");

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

fn embed_windows_resources(manifest_dir: &Path) {
    println!("cargo:rerun-if-changed=ui/icon.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-env-changed=NUVORA_RELEASE_VERSION");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Ok(out_dir) = env::var("OUT_DIR").map(PathBuf::from) else {
        return;
    };
    let ico_path = manifest_dir.join("ui").join("icon.ico");
    if !ico_path.exists() {
        println!("cargo:warning=ui/icon.ico not found; skipping Windows icon embedding");
        return;
    }
    let Some(rc) = find_rc() else {
        println!("cargo:warning=rc.exe not found in PATH or Windows Kits; skipping Windows resource embedding");
        return;
    };

    let raw_version = env::var("NUVORA_RELEASE_VERSION")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "1.0.0".to_string()));
    let display_version = raw_version.trim().trim_start_matches('v').to_string();
    let (maj, min, pat, bld) = parse_numeric_version(&display_version);
    let file_ver_str = format!("{maj}.{min}.{pat}.{bld}");

    let rc_file = out_dir.join("nuvora_resources.rc");
    let res_file = out_dir.join("nuvora_resources.res");
    let escaped_ico = ico_path.to_string_lossy().replace('\\', "\\\\");

    let rc_content = format!(
        "#pragma code_page(65001)\n\
         1 ICON \"{escaped_ico}\"\n\
         \n\
         1 VERSIONINFO\n\
         FILEVERSION {maj},{min},{pat},{bld}\n\
         PRODUCTVERSION {maj},{min},{pat},{bld}\n\
         FILEFLAGSMASK 0x3fL\n\
         FILEFLAGS 0x0L\n\
         FILEOS 0x00040004L\n\
         FILETYPE 0x1L\n\
         FILESUBTYPE 0x0L\n\
         BEGIN\n\
             BLOCK \"StringFileInfo\"\n\
             BEGIN\n\
                 BLOCK \"040904b0\"\n\
                 BEGIN\n\
                     VALUE \"CompanyName\", \"Nuvora\\0\"\n\
                     VALUE \"FileDescription\", \"Nuvora — Explore Beyond.\\0\"\n\
                     VALUE \"FileVersion\", \"{file_ver_str}\\0\"\n\
                     VALUE \"InternalName\", \"Nuvora\\0\"\n\
                     VALUE \"LegalCopyright\", \"Copyright (c) 2026 Nuvora\\0\"\n\
                     VALUE \"OriginalFilename\", \"Nuvora.exe\\0\"\n\
                     VALUE \"ProductName\", \"Nuvora\\0\"\n\
                     VALUE \"ProductVersion\", \"{display_version}\\0\"\n\
                     VALUE \"Comments\", \"Explore Beyond.\\0\"\n\
                 END\n\
             END\n\
             BLOCK \"VarFileInfo\"\n\
             BEGIN\n\
                 VALUE \"Translation\", 0x0409, 1200\n\
             END\n\
         END\n"
    );

    if let Err(e) = fs::write(&rc_file, rc_content) {
        panic!("Failed to write Windows resource script: {e}");
    }

    let status = Command::new(rc)
        .args(["/nologo", "/fo"])
        .arg(&res_file)
        .arg(&rc_file)
        .status()
        .expect("Failed to execute Windows Resource Compiler (rc.exe)");
    assert!(status.success() && res_file.exists(), "rc.exe failed to compile Windows resources");

    println!("cargo:rustc-link-arg-bins={}", res_file.display());
}

fn main() {
    let Ok(manifest_dir) = env::var("CARGO_MANIFEST_DIR").map(PathBuf::from) else {
        return;
    };
    build_frontend(&manifest_dir);
    embed_windows_resources(&manifest_dir);
}
