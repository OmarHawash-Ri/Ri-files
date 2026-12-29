// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Launching things: default app, "Open with", terminal, MIME queries, system clipboard bridge.
//! Linux: xdg-open / gio / desktop entries (`apps_unix.rs`). Windows: ShellExecute (`apps_win.rs`).
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct App { pub name: String, pub file: PathBuf, pub icon: String, pub id: String, pub is_default: bool }

fn encode_uri(p: &Path) -> String {
    let mut s = String::from("file://");
    for b in p.to_string_lossy().bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { s.push(b as char) } else { s.push_str(&format!("%{b:02X}")) }
    }
    s
}

pub fn parse_uri_list(s: &str) -> Vec<PathBuf> {
    s.lines().filter_map(|l| l.trim().strip_prefix("file://")).map(|u| PathBuf::from(crate::trash::percent_decode(u))).filter(|p| p.exists()).collect()
}

/// Windows and macOS have no MIME database we can ask: the common types, by extension.
#[cfg(any(windows, target_os = "macos"))]
fn mime_by_ext(p: &Path) -> String {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match ext.as_str() {
        "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "gif" => "image/gif", "webp" => "image/webp", "bmp" => "image/bmp", "svg" => "image/svg+xml",
        "txt" | "log" => "text/plain", "md" => "text/markdown", "html" | "htm" => "text/html", "json" => "application/json", "pdf" => "application/pdf",
        "zip" => "application/zip", "mp3" => "audio/mpeg", "mp4" => "video/mp4", "mkv" => "video/x-matroska",
        _ => "application/octet-stream",
    }.into()
}

/// The system clipboard's file list, shared with Explorer and Finder.
#[cfg(any(windows, target_os = "macos"))]
mod files_clipboard {
    use std::path::PathBuf;
    fn off() -> bool { std::env::var_os("RI_NO_SYSCLIP").is_some() || std::env::var_os("RI_SELFTEST").is_some() }
    pub fn clipboard_set_files(paths: &[PathBuf]) {
        if off() { return; }
        if let Ok(mut c) = arboard::Clipboard::new() { let _ = c.set().file_list(paths); }
    }
    pub fn clipboard_get_files() -> Vec<PathBuf> {
        if off() { return Vec::new(); }
        arboard::Clipboard::new().and_then(|mut c| c.get().file_list()).unwrap_or_default()
    }
}
#[cfg(any(windows, target_os = "macos"))]
pub use files_clipboard::*;

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "apps_unix.rs"]
mod imp;
#[cfg(target_os = "macos")]
#[path = "apps_mac.rs"]
mod imp;
#[cfg(windows)]
#[path = "apps_win.rs"]
mod imp;
pub use imp::*;
