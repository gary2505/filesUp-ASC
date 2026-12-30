// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    if let Some(code) = app_lib::run_impact_reader() {
        std::process::exit(code);
    }
    app_lib::run();
}
