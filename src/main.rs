// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
#![allow(deprecated)] // egui 0.38 renamed Id::new; the old name still works
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod app;
mod peek;
mod recent;
mod apps;
mod archive;
mod chrome;
mod config;
mod dialogs;
mod distro;
mod docview;
mod rtl;
#[cfg(all(unix, not(target_os = "macos")))]
mod dnd_out;
#[cfg(any(windows, target_os = "macos"))]
#[path = "dnd_out_win.rs"]
mod dnd_out;
mod drives;
mod fmservice;
mod fsx;
mod glass;
mod icons;
mod jobs;
mod keymap;
#[cfg(test)]
mod ports_tests;
mod model;
mod pdf;
mod search;
mod sys;
mod selftest;
mod demo;
mod extras;
/// When the process started (for the demo recorder's start-up time).
pub static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
mod theme;
mod themeicons;
mod thumbs;
mod trash;
mod update;
mod tree;
mod views;
mod welcome;
#[cfg(test)]
mod tests;

/// The window/taskbar icon: the 256 px icon from `packaging/icons`.
fn app_icon() -> eframe::egui::IconData {
    let img = image::load_from_memory(include_bytes!("../packaging/icons/hicolor/256x256/apps/ri-files.png")).expect("icon").to_rgba8();
    eframe::egui::IconData { width: img.width(), height: img.height(), rgba: img.into_raw() }
}

fn main() -> eframe::Result {
    // many short-lived worker threads: without a cap glibc keeps a separate heap for each and memory stays high
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe { libc::mallopt(libc::M_ARENA_MAX, 4); }
    START.get_or_init(std::time::Instant::now);
    let raw: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if raw.first().is_some_and(|a| a == "--pdf-pages") {
        if let [_, file, dir] = raw.as_slice() && let Some(n) = pdf::render(std::path::Path::new(file), std::path::Path::new(dir)) { println!("{n}"); }
        return Ok(());
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--daemon") { fmservice::daemon(); return Ok(()); }
    let new_window = args.iter().any(|a| a == "--new-window");
    // files to select, from "Show in folder" (`--select=/path/file`, repeatable)
    let selects: Vec<std::path::PathBuf> = args.iter().filter_map(|a| a.strip_prefix("--select=")).map(std::path::PathBuf::from).collect();
    let start = args.iter().find(|a| !a.starts_with("--")).map(std::path::PathBuf::from).filter(|p| p.is_dir())
        .or_else(|| selects.first().and_then(|p| p.parent()).map(|p| p.to_path_buf()).filter(|p| p.is_dir()));
    // already running? hand the folder to that instance (it also answers other apps' "show in folder")
    if !new_window && std::env::var_os("RI_SELFTEST").is_none() && std::env::var_os("RI_SHOTS").is_none() && std::env::var_os("RI_DEMO").is_none() && std::env::var_os("RI_BENCH").is_none() {
        if !selects.is_empty() && fmservice::forward_items(&selects) { return Ok(()); }
        let folder = start.clone().or_else(dirs::home_dir).unwrap_or_else(|| std::path::PathBuf::from(if cfg!(windows) { "C:\\" } else { "/" }));
        if fmservice::forward(&folder) { return Ok(()); }
    }
    let cfg = config::Config::load();
    // read the first folder while the window is being created (the same choice `App::new` makes)
    let first = start.clone().or_else(|| cfg.tabs.iter().map(std::path::PathBuf::from).find(|p| p.is_dir())).or_else(dirs::home_dir);
    if let Some(d) = first.filter(|p| p.is_dir()) { fsx::prefetch(d, cfg.sort_key == "name" && cfg.view != "photos"); }
    let opts = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size(cfg.win)
            .with_min_inner_size([640.0, 420.0])
            .with_title("Ri Files")
            .with_decorations(false)
            .with_transparent(true)
            .with_app_id("ri-files")
            .with_icon(std::sync::Arc::new(app_icon())),
        ..Default::default()
    };
    eframe::run_native("Ri Files", opts, Box::new(move |cc| { let mut a = app::App::new(cc, start); if !selects.is_empty() { a.select_after(selects.clone()); } Ok(Box::new(a)) }))
}
