mod engine;
mod hotkey;
mod ipc;
mod mouse;
mod settings;
mod ui;
mod waker;

use std::{
    path::PathBuf,
    process::ExitCode,
    sync::{Arc, Mutex},
};

const USAGE: &str =
    "usage: tux-clicker [start|stop|toggle|--version]\nWith no argument, opens the window. The others control an open window.";

fn config_path() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
    base.join("tux-clicker/profiles.toml")
}

fn run() -> Result<(), String> {
    let arg = std::env::args().nth(1);
    match arg.as_deref() {
        Some("-h" | "--help") => {
            println!("{USAGE}");
            return Ok(());
        }
        Some("-V" | "--version") => {
            println!("tux-clicker {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        _ => {}
    }
    let socket = ipc::socket_path().ok_or("XDG_RUNTIME_DIR is not set")?;
    if let Some(arg) = arg {
        if ipc::parse(&arg).is_none() {
            return Err(format!("unknown command: {arg}\n{USAGE}"));
        }
        return ipc::send(&socket, &arg).map_err(|_| "Tux Clicker is not open".into());
    }
    let path = config_path();
    let (profiles, load_error) = match settings::Profiles::load(&path) {
        Ok(p) => (p, None),
        Err(e) => (Default::default(), Some(e)),
    };
    let engine = engine::spawn(mouse::Uinput::default(), profiles.profiles[&profiles.active].clone());
    ipc::listen(&socket, engine.clone()).map_err(|e| e.to_string())?;
    let matcher = Arc::new(Mutex::new(hotkey::Matcher::new(profiles.hotkey)));
    hotkey::listen(matcher.clone(), engine.clone());
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_app_id("tux-clicker")
            .with_inner_size([400.0, 680.0])
            .with_min_inner_size([340.0, 360.0])
            .with_icon(ui::icon()),
        ..Default::default()
    };
    eframe::run_native("Tux Clicker", options, Box::new(|cc| Ok(Box::new(ui::App::new(cc, engine, matcher, profiles, path, load_error)))))
        .map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
