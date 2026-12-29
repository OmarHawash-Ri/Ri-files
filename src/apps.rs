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

#[cfg(unix)]
#[path = "apps_unix.rs"]
mod imp;
#[cfg(windows)]
#[path = "apps_win.rs"]
mod imp;
pub use imp::*;
