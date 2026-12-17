#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod art;
mod dialogs;
mod editor;
mod icons;
mod keymap;
mod keys;
mod marks;
mod kit;
mod overview;
mod places;
mod prefs;
mod shell;
mod tabs;
mod theme;
mod tree;
mod view;

use std::path::PathBuf;

use eframe::UserEvent;
use winit::event_loop::{DeviceEvents, EventLoop};

fn home() -> PathBuf {
    if let Ok(dir) = std::env::var("HARBOR_HOME") {
        return PathBuf::from(dir);
    }

    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    if cfg!(windows) {
        return var("APPDATA").unwrap_or_default().join("Harbor");
    }

    let user = var("HOME").unwrap_or_default();
    if cfg!(target_os = "macos") {
        return user.join("Library/Application Support/Harbor");
    }

    var("XDG_CONFIG_HOME").unwrap_or_else(|| user.join(".config")).join("harbor")
}

#[cfg(windows)]
fn present_now(opts: &mut eframe::NativeOptions) {
    opts.wgpu_options.surface.present_mode = eframe::wgpu::PresentMode::AutoNoVsync;
}

#[cfg(target_os = "linux")]
fn present_now(opts: &mut eframe::NativeOptions) {
    opts.glow_options.vsync = false;
}

#[cfg(target_os = "macos")]
fn present_now(_: &mut eframe::NativeOptions) {}

fn run() -> anyhow::Result<()> {
    let home = home();
    let Some(_lock) = harbor_core::store::lock(&home)? else {
        anyhow::bail!("Harbor is already open.");
    };
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).filter(|p| p.is_file()).collect();
    let icon = egui::IconData { rgba: theme::app_icon(128), width: 128, height: 128 };
    let mut opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Harbor").with_app_id("harbor").with_icon(icon).with_inner_size([1320.0, 820.0]).with_min_inner_size([680.0, 420.0]),
        ..Default::default()
    };
    present_now(&mut opts);
    let events = EventLoop::<UserEvent>::with_user_event().build()?;
    events.listen_device_events(DeviceEvents::Never);
    let router = keys::Router::default();
    #[cfg(windows)]
    keys::system::install(&router);
    let shared = router.clone();
    let inner = eframe::create_native("Harbor", opts, Box::new(move |cc| Ok(Box::new(app::App::new(cc, &home, shared, files)?))), &events);
    events.run_app(&mut keys::Shell::new(inner, router))?;

    Ok(())
}

fn main() {
    env_logger::init();
    if let Err(e) = run() {
        eprintln!("{e:#}");
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Harbor").set_description(format!("{e:#}")).show();
        std::process::exit(1);
    }
}
