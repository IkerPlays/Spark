//! Spark game engine: project manager, settings and self-updater.

pub mod app;
pub mod editor;
pub mod i18n;
pub mod paths;
pub mod project;
pub mod runtime;
pub mod scene;
pub mod script;
pub mod settings;
pub mod system;
pub mod theme;
pub mod ui;
pub mod updater;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const REPO: &str = "IkerPlays/Spark";

fn options() -> eframe::NativeOptions {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("assets/icon.png is a valid PNG");
    eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("Spark")
            .with_app_id("spark")
            .with_icon(icon)
            .with_inner_size([960.0, 640.0])
            .with_min_inner_size([360.0, 480.0]),
        ..Default::default()
    }
}

fn start(options: eframe::NativeOptions, paths: paths::Paths) -> eframe::Result {
    eframe::run_native(
        "Spark",
        options,
        Box::new(move |cc| Ok(Box::new(app::SparkApp::new(cc, paths)))),
    )
}

/// Desktop and iOS entry point.
#[cfg(not(target_os = "android"))]
pub fn run() -> eframe::Result {
    start(options(), paths::Paths::detect())
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(android_app: winit::platform::android::activity::AndroidApp) {
    let paths = paths::Paths::android(&android_app);
    let mut options = options();
    options.android_app = Some(android_app);
    if let Err(err) = start(options, paths) {
        eprintln!("Spark failed to start: {err}");
    }
}

/// Handles command line flags. Returns an exit code if the GUI must not start.
pub fn cli(args: &[String]) -> Option<i32> {
    match args.first()?.as_str() {
        "--version" => {
            println!("Spark {VERSION}");
            Some(0)
        }
        "--check-update" | "--apply-update" => {
            let apply = args[0] == "--apply-update";
            let devbuilds = args.iter().any(|a| a == "--devbuilds");
            match updater::run_cli(devbuilds, apply) {
                Ok(message) => {
                    println!("{message}");
                    Some(0)
                }
                Err(err) => {
                    eprintln!("{err}");
                    Some(1)
                }
            }
        }
        _ => None,
    }
}
