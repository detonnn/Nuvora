#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[allow(dead_code)] // dipakai penuh di Fase 2
mod adblock;
mod browser;
mod privacy;
mod storage;

fn main() {
    if let Err(e) = browser::run() {
        eprintln!("fatal: {e}");
        std::process::exit(1);
    }
}
