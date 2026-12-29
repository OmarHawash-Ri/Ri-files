// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Windows launching. UNTESTED: written against `windows-sys`/std, never compiled or run (no Windows toolchain on the dev machine).
//! Open uses ShellExecute (the file's registered handler). There is no per-type application list or default-app editing yet,
//! and the files clipboard is not bridged to the system clipboard.
use super::App;
use crate::sys::{wide_path, wide_str};
use std::{
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn detached(c: &mut Command) -> std::io::Result<()> {
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW).spawn().map(|_| ())
}

/// Opens the file or folder with whatever Windows has registered for it.
pub fn open_default(p: &Path) -> Result<(), String> {
    let verb = wide_str("open");
    let file = wide_path(p);
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), SW_SHOWNORMAL) };
    // ShellExecute reports success with a value above 32
    if (r as isize) > 32 { Ok(()) } else { Err(format!("could not open {} (ShellExecute code {})", p.display(), r as isize)) }
}

/// No MIME database on Windows: a few common types by extension, else a generic type.
pub fn mime_of(p: &Path) -> String {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "gif" => "image/gif", "webp" => "image/webp", "bmp" => "image/bmp", "svg" => "image/svg+xml",
        "txt" | "log" => "text/plain", "md" => "text/markdown", "html" | "htm" => "text/html", "json" => "application/json", "pdf" => "application/pdf",
        "zip" => "application/zip", "mp3" => "audio/mpeg", "mp4" => "video/mp4", "mkv" => "video/x-matroska",
        _ => "application/octet-stream",
    }.into()
}

pub fn default_id(_mime: &str) -> Option<String> { None }
pub fn apps_for(_mime: &str) -> Vec<App> { Vec::new() }
pub fn all_apps() -> Vec<App> { Vec::new() }
pub fn set_default(_app: &App, _mime: &str) -> Result<(), String> { Err("Changing default apps is not supported on Windows yet; use Settings > Apps > Default apps".into()) }

/// `app.file` is the program to run.
pub fn open_with(app: &App, paths: &[PathBuf]) -> Result<(), String> {
    let mut c = Command::new(&app.file);
    c.args(paths);
    detached(&mut c).map_err(|e| e.to_string())
}

/// Opens a console window running `argv` (e.g. `rclone config`).
pub fn open_terminal_cmd(argv: &[&str], preferred: &str) -> Result<(), String> {
    let mut c = if preferred.is_empty() { let mut c = Command::new("cmd"); c.args(["/C", "start", "", "cmd", "/K"]); c } else { Command::new(preferred) };
    c.args(argv);
    detached(&mut c).map_err(|e| e.to_string())
}

/// Windows Terminal when installed, else a plain console, in `dir`.
pub fn open_terminal(dir: &Path, preferred: &str) -> Result<(), String> {
    if !preferred.is_empty() {
        let mut c = Command::new(preferred);
        c.current_dir(dir);
        if detached(&mut c).is_ok() { return Ok(()); }
    }
    let mut wt = Command::new("wt");
    wt.arg("-d").arg(dir);
    if detached(&mut wt).is_ok() { return Ok(()); }
    let mut c = Command::new("cmd");
    c.args(["/C", "start", "", "cmd"]).current_dir(dir);
    detached(&mut c).map_err(|e| e.to_string())
}

pub fn clipboard_set_files(_paths: &[PathBuf]) {}
pub fn clipboard_get_files() -> Vec<PathBuf> { Vec::new() }
