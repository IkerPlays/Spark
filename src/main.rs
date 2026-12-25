#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(target_os = "android"))]
fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = spark::cli(&args) {
        std::process::exit(code);
    }
    spark::run()
}

#[cfg(target_os = "android")]
fn main() {}
