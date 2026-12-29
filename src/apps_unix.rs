// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Launching things: default app, "Open with", terminal, MIME queries, system clipboard bridge.
use super::{encode_uri, parse_uri_list, App};
use std::{
    io::Write,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

fn detached(c: &mut Command) -> std::io::Result<()> {
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn().map(|_| ())
}

pub fn open_default(p: &Path) -> Result<(), String> {
    detached(Command::new("xdg-open").arg(p)).map_err(|e| format!("xdg-open: {e}"))
}

pub fn mime_of(p: &Path) -> String {
    Command::new("xdg-mime").args(["query", "filetype"]).arg(p).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| "application/octet-stream".into())
}

fn desktop_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = dirs::data_dir().map(|d| vec![d.join("applications")]).unwrap_or_default();
    for d in std::env::var("XDG_DATA_DIRS").unwrap_or("/usr/local/share:/usr/share".into()).split(':') { dirs.push(Path::new(d).join("applications")); }
    dirs.push("/var/lib/flatpak/exports/share/applications".into());
    if let Some(h) = dirs::home_dir() { dirs.push(h.join(".local/share/flatpak/exports/share/applications")); }
    dirs.push("/var/lib/snapd/desktop/applications".into());
    dirs
}

fn desktop_file(id: &str) -> Option<PathBuf> { desktop_dirs().into_iter().map(|d| d.join(id)).find(|p| p.exists()) }

/// Reads `Name=`, `Icon=` (first, un-localised, in [Desktop Entry]) and whether the entry should be listed at all.
fn read_desktop(file: &Path) -> Option<App> {
    let t = std::fs::read_to_string(file).ok()?;
    let (mut name, mut icon, mut hidden, mut in_entry, mut is_app) = (None, String::new(), false, false, false);
    for l in t.lines() {
        let l = l.trim();
        if l.starts_with('[') { in_entry = l == "[Desktop Entry]"; continue; }
        if !in_entry { continue; }
        if let Some(v) = l.strip_prefix("Name=") { name.get_or_insert(v.to_string()); }
        else if let Some(v) = l.strip_prefix("Icon=") { if icon.is_empty() { icon = v.to_string(); } }
        else if l == "NoDisplay=true" || l == "Hidden=true" { hidden = true; }
        else if l == "Type=Application" { is_app = true; }
    }
    if hidden || !is_app { return None; }
    let id = file.file_name()?.to_string_lossy().into_owned();
    Some(App { name: name.unwrap_or_else(|| id.trim_end_matches(".desktop").to_string()), file: file.to_path_buf(), icon, id, is_default: false })
}

pub fn default_id(mime: &str) -> Option<String> {
    Command::new("xdg-mime").args(["query", "default", mime]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|s| !s.is_empty())
}

/// Applications that claim this MIME type, the user's default first, duplicates (same name) removed.
pub fn apps_for(mime: &str) -> Vec<App> {
    let Ok(o) = Command::new("gio").args(["mime", mime]).output() else { return vec![] };
    let def = default_id(mime);
    let (mut seen, mut names) = (std::collections::HashSet::new(), std::collections::HashSet::new());
    let mut out: Vec<App> = Vec::new();
    for l in String::from_utf8_lossy(&o.stdout).lines() {
        if !l.starts_with(char::is_whitespace) { continue; }
        let id = l.trim().to_string();
        if !id.ends_with(".desktop") || !seen.insert(id.clone()) { continue; }
        // `read_desktop` drops NoDisplay entries; a default that is hidden is still worth showing, so fall back to a bare entry.
        let Some(file) = desktop_file(&id) else { continue };
        let Some(mut a) = read_desktop(&file).or_else(|| Some(App { name: id.trim_end_matches(".desktop").into(), file: file.clone(), icon: String::new(), id: id.clone(), is_default: false })) else { continue };
        a.is_default = def.as_deref() == Some(id.as_str());
        if !names.insert(a.name.clone()) && !a.is_default { continue; }
        out.push(a);
    }
    out.sort_by_key(|a| !a.is_default);
    out
}

/// Every installed GUI application, for the "choose application" dialog.
pub fn all_apps() -> Vec<App> {
    let (mut seen, mut out) = (std::collections::HashSet::new(), Vec::new());
    for d in desktop_dirs() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map(|x| x != "desktop").unwrap_or(true) { continue; }
            let id = e.file_name().to_string_lossy().into_owned();
            if !seen.insert(id) { continue; }
            if let Some(a) = read_desktop(&p) { out.push(a); }
        }
    }
    out.sort_by_key(|a| a.name.to_lowercase());
    out.dedup_by(|a, b| a.name == b.name);
    out
}

/// Makes `app` the default for `mime` (writes ~/.config/mimeapps.list through xdg-mime).
pub fn set_default(app: &App, mime: &str) -> Result<(), String> {
    let o = Command::new("xdg-mime").args(["default", &app.id, mime]).output().map_err(|e| format!("xdg-mime: {e}"))?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

pub fn open_with(app: &App, paths: &[PathBuf]) -> Result<(), String> {
    let mut c = Command::new("gio");
    c.arg("launch").arg(&app.file);
    for p in paths { c.arg(p); }
    detached(&mut c).map_err(|e| e.to_string())
}

/// Opens a terminal window running `argv` (e.g. `rclone config`).
pub fn open_terminal_cmd(argv: &[&str], preferred: &str) -> Result<(), String> {
    let mut cands: Vec<&str> = vec![];
    if !preferred.is_empty() { cands.push(preferred); }
    cands.extend(["konsole", "gnome-terminal", "kitty", "alacritty", "foot", "wezterm", "xfce4-terminal", "xterm"]);
    for t in cands {
        if Command::new("sh").args(["-c", &format!("command -v {t} >/dev/null")]).status().map(|s| s.success()).unwrap_or(false) {
            let mut c = Command::new(t);
            c.arg(if t == "gnome-terminal" { "--" } else { "-e" }).args(argv);
            return detached(&mut c).map_err(|e| e.to_string());
        }
    }
    Err("no terminal emulator found".into())
}

pub fn open_terminal(dir: &Path, preferred: &str) -> Result<(), String> {
    let mut cands: Vec<&str> = vec![];
    if !preferred.is_empty() { cands.push(preferred); }
    cands.extend(["konsole", "gnome-terminal", "kitty", "alacritty", "foot", "wezterm", "xfce4-terminal", "xterm"]);
    for t in cands {
        if Command::new("sh").args(["-c", &format!("command -v {t} >/dev/null")]).status().map(|s| s.success()).unwrap_or(false) {
            let mut c = Command::new(t);
            match t { "konsole" => { c.arg("--workdir").arg(dir); } "gnome-terminal" => { c.arg(format!("--working-directory={}", dir.display())); } _ => {} }
            c.current_dir(dir);
            return detached(&mut c).map_err(|e| e.to_string());
        }
    }
    Err("no terminal emulator found".into())
}


// ---- clipboard (text/uri-list) ----
pub fn clipboard_set_files(paths: &[PathBuf]) {
    if std::env::var_os("RI_NO_SYSCLIP").is_some() || std::env::var_os("RI_SELFTEST").is_some() { return; }
    let text: String = paths.iter().map(|p| encode_uri(p) + "\r\n").collect();
    if let Ok(mut c) = Command::new("wl-copy").args(["--type", "text/uri-list"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        if let Some(mut si) = c.stdin.take() { let _ = si.write_all(text.as_bytes()); }
    } else if let Ok(mut c) = Command::new("xclip").args(["-selection", "clipboard", "-t", "text/uri-list"]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        if let Some(mut si) = c.stdin.take() { let _ = si.write_all(text.as_bytes()); }
    }
}

pub fn clipboard_get_files() -> Vec<PathBuf> {
    if std::env::var_os("RI_NO_SYSCLIP").is_some() || std::env::var_os("RI_SELFTEST").is_some() { return vec![]; }
    // Never let a stalled clipboard helper freeze the UI: read on a thread and give up after 600 ms.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let o = Command::new("wl-paste").args(["-t", "text/uri-list", "--no-newline"]).stdin(Stdio::null()).stderr(Stdio::null()).output()
            .or_else(|_| Command::new("xclip").args(["-selection", "clipboard", "-o", "-t", "text/uri-list"]).stdin(Stdio::null()).stderr(Stdio::null()).output());
        let _ = tx.send(o.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default());
    });
    rx.recv_timeout(std::time::Duration::from_millis(600)).map(|s| parse_uri_list(&s)).unwrap_or_default()
}

