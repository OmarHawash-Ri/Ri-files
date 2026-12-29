// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! macOS launching: `open`, the applications folders, Terminal.
use super::App;
use std::{
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn detached(c: &mut Command) -> std::io::Result<()> {
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(|mut ch| { std::thread::spawn(move || ch.wait()); })
}

/// Runs a short command and reports what it printed on failure.
fn run(c: &mut Command) -> Result<(), String> {
    let o = c.stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

pub fn open_default(p: &Path) -> Result<(), String> { run(Command::new("/usr/bin/open").arg(p)) }

pub fn mime_of(p: &Path) -> String { super::mime_by_ext(p) }

pub fn default_id(_mime: &str) -> Option<String> { None }
/// The menu offers "choose another application", which lists everything installed.
pub fn apps_for(_mime: &str) -> Vec<App> { Vec::new() }

pub fn all_apps() -> Vec<App> {
    let mut dirs = vec![PathBuf::from("/Applications"), PathBuf::from("/Applications/Utilities"), PathBuf::from("/System/Applications"), PathBuf::from("/System/Applications/Utilities")];
    if let Some(h) = dirs::home_dir() { dirs.push(h.join("Applications")); }
    let mut out: Vec<App> = dirs.iter().filter_map(|d| std::fs::read_dir(d).ok()).flatten().flatten().filter_map(|e| {
        let p = e.path();
        if p.extension().is_none_or(|x| x != "app") { return None; }
        let name = p.file_stem()?.to_string_lossy().into_owned();
        Some(App { id: name.clone(), name, file: p, icon: String::new(), is_default: false })
    }).collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

pub fn set_default(_app: &App, _mime: &str) -> Result<(), String> { Err("macOS changes default apps in Finder: Get Info, Open with, Change All".into()) }

pub fn open_with(app: &App, paths: &[PathBuf]) -> Result<(), String> { run(Command::new("/usr/bin/open").arg("-a").arg(&app.file).args(paths)) }

fn script_quote(s: &str) -> String { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")) }

/// Opens a Terminal window running `argv` (e.g. `rclone config`).
pub fn open_terminal_cmd(argv: &[&str], _preferred: &str) -> Result<(), String> {
    let line = argv.iter().map(|a| format!("'{}'", a.replace('\'', "'\\''"))).collect::<Vec<_>>().join(" ");
    detached(Command::new("/usr/bin/osascript").arg("-e").arg(format!("tell application \"Terminal\" to do script {}", script_quote(&line))).arg("-e").arg("tell application \"Terminal\" to activate")).map_err(|e| e.to_string())
}

/// `preferred` is an application name such as "iTerm"; Terminal otherwise.
pub fn open_terminal(dir: &Path, preferred: &str) -> Result<(), String> {
    if !preferred.is_empty() && run(Command::new("/usr/bin/open").arg("-a").arg(preferred).arg(dir)).is_ok() { return Ok(()); }
    run(Command::new("/usr/bin/open").arg("-a").arg("Terminal").arg(dir))
}
