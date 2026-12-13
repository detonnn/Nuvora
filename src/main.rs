#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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
