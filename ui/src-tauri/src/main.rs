#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use browser_core::{init_tracing, run};

fn main() {
    init_tracing();
    run(tauri::generate_context!()).expect("Failed to run browser");
}
