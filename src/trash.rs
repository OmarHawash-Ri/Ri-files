// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Trash / Recycle Bin. Linux: the freedesktop.org Trash (`trash_unix.rs`). Windows: the Recycle Bin (`trash_win.rs`).
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct TrashItem { pub name: String, pub file: PathBuf, pub orig: PathBuf, pub deleted: String, pub is_dir: bool, pub size: u64, pub root: PathBuf }

pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            // bytes, not `&s[..]`: what follows '%' may be part of a multi-byte character
            let hex = |k: usize| b.get(k).and_then(|&c| (c as char).to_digit(16));
            if let (Some(h), Some(l)) = (hex(i + 1), hex(i + 2)) { out.push((h * 16 + l) as u8); i += 3; continue; }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "trash_unix.rs"]
mod imp;
#[cfg(target_os = "macos")]
#[path = "trash_mac.rs"]
mod imp;
#[cfg(windows)]
#[path = "trash_win.rs"]
mod imp;
pub use imp::*;
