// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Drives, network mounts, phones and cloud drives. Linux: lsblk + udisks + GVfs + rclone (`drives_unix.rs`).
//! Windows: logical drives through the Win32 API (`drives_win.rs`).
use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct Drive {
    pub label: String,
    pub dev: String,
    pub mount: Option<PathBuf>,
    pub size: u64,
    pub used: u64,
    pub removable: bool,
}

#[derive(Clone, Debug)]
pub struct Device { pub name: String, pub args: Vec<String> }

#[derive(Clone, Default)]
pub struct Scan { pub drives: Vec<Drive>, pub devices: Vec<Device>, /// Messages from auto-mounting freshly plugged drives (text, is_error).
    pub events: Vec<(String, bool)>, /// `None` when rclone is not installed.
    pub remotes: Option<Vec<String>> }

pub fn parse_devices(txt: &str) -> Vec<Device> {
    let mut out = Vec::new();
    let (mut name, mut kind, mut mounted, mut dev, mut root) = (String::new(), false, false, None::<String>, None::<String>);
    let mut flush = |name: &mut String, kind: &mut bool, mounted: &mut bool, dev: &mut Option<String>, root: &mut Option<String>| {
        if !name.is_empty() && *kind && !*mounted {
            if let Some(r) = root.take() { out.push(Device { name: name.clone(), args: vec![r] }); }
            else if let Some(d) = dev.take() { out.push(Device { name: name.clone(), args: vec!["-d".into(), d] }); }
        }
        *name = String::new(); *kind = false; *mounted = false; *dev = None; *root = None;
    };
    for l in txt.lines() {
        let t = l.trim();
        if t.starts_with("Volume(") { flush(&mut name, &mut kind, &mut mounted, &mut dev, &mut root); name = t.split_once(": ").map(|x| x.1.to_string()).unwrap_or_default(); }
        else if t.starts_with("Drive(") { flush(&mut name, &mut kind, &mut mounted, &mut dev, &mut root); }
        else if t.starts_with("Type:") && (t.contains("MTP") || t.contains("GPhoto") || t.contains("PTP")) { kind = true; }
        else if t.starts_with("Mount(") { mounted = true; }
        else if let Some(v) = t.strip_prefix("unix-device:") { dev = Some(v.trim().trim_matches('\'').to_string()); }
        else if let Some(v) = t.strip_prefix("activation_root=") { root = Some(v.trim().to_string()); }
    }
    flush(&mut name, &mut kind, &mut mounted, &mut dev, &mut root);
    out
}

pub fn cloud_dir(remote: &str) -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("ri-files").join("cloud").join(remote.trim_end_matches(':'))
}

/// Cloud folders that their own apps keep in step (iCloud, OneDrive, Dropbox, Google Drive): plain folders, so they just work.
#[cfg(any(windows, target_os = "macos"))]
pub fn synced_folders() -> Vec<Drive> {
    let Some(home) = dirs::home_dir() else { return Vec::new() };
    let mut found: Vec<(String, PathBuf)> = ["OneDrive", "Dropbox", "Google Drive", "iCloudDrive"].iter().map(|n| (n.to_string(), home.join(n))).collect();
    if cfg!(target_os = "macos") {
        found.push(("iCloud Drive".into(), home.join("Library/Mobile Documents/com~apple~CloudDocs")));
        for e in std::fs::read_dir(home.join("Library/CloudStorage")).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            found.push((n.split_once('-').map_or(n.clone(), |(a, _)| a.to_string()), e.path()));
        }
    }
    found.into_iter().filter(|(_, p)| p.is_dir()).map(|(label, p)| {
        let (free, total) = crate::sys::free_space(&p).unwrap_or((0, 0));
        Drive { label, dev: String::new(), mount: Some(p), size: total, used: total.saturating_sub(free), removable: false }
    }).collect()
}

pub fn full_scan() -> Scan { Scan { drives: scan(), devices: devices(), remotes: rclone_remotes(), events: vec![] } }

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "drives_unix.rs"]
mod imp;
#[cfg(target_os = "macos")]
#[path = "drives_mac.rs"]
mod imp;
#[cfg(windows)]
#[path = "drives_win.rs"]
mod imp;
pub use imp::*;
