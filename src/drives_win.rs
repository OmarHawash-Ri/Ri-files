// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Windows drives. UNTESTED: written against `windows-sys`, never compiled or run (no Windows toolchain on the dev machine).
//! Lists logical drives (fixed, removable, network). Mounting, ejecting, GVfs/MTP devices and rclone mounts are Linux-only for now.
use super::{Device, Drive, Scan};
use crate::sys::wide_str;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW};
use windows_sys::Win32::System::WindowsProgramming::{DRIVE_FIXED, DRIVE_REMOTE, DRIVE_REMOVABLE};

fn volume_label(root: &str) -> String {
    let w = wide_str(root);
    let mut name = [0u16; 261];
    let ok = unsafe { GetVolumeInformationW(w.as_ptr(), name.as_mut_ptr(), name.len() as u32, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), 0) };
    if ok == 0 { return String::new(); }
    let n = name.iter().position(|&c| c == 0).unwrap_or(name.len());
    String::from_utf16_lossy(&name[..n])
}

pub fn scan() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for i in 0..26u32 {
        if mask & (1 << i) == 0 { continue; }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{letter}:\\");
        let ty = unsafe { GetDriveTypeW(wide_str(&root).as_ptr()) };
        if ty != DRIVE_FIXED && ty != DRIVE_REMOVABLE && ty != DRIVE_REMOTE { continue; }
        let (free, total) = crate::sys::free_space(Path::new(&root)).unwrap_or((0, 0));
        let label = volume_label(&root);
        let label = if label.is_empty() { format!("{} ({letter}:)", if ty == DRIVE_REMOTE { "Network drive" } else if ty == DRIVE_REMOVABLE { "Removable disk" } else { "Local Disk" }) } else { format!("{label} ({letter}:)") };
        out.push(Drive { label, dev: format!("{letter}:"), mount: Some(PathBuf::from(&root)), size: total, used: total.saturating_sub(free), removable: ty == DRIVE_REMOVABLE });
    }
    out
}

const NO: &str = "Not supported on Windows yet";
pub fn mount(_dev: &str) -> Result<PathBuf, String> { Err(NO.into()) }
pub fn unmount(_dev: &str) -> Result<(), String> { Err(NO.into()) }
pub fn eject(_dev: &str) -> Result<(), String> { Err("Use “Safely Remove Hardware” in the taskbar".into()) }

pub fn network_mounts() -> Vec<(String, PathBuf)> { Vec::new() }
pub fn connect(_uri: &str, _user: &str, _pass: &str) -> Result<(), String> { Err("Network locations: map a drive in Explorer; connecting from here is Linux-only for now".into()) }
pub fn disconnect(_path: &Path) -> Result<(), String> { Err(NO.into()) }
pub fn devices() -> Vec<Device> { Vec::new() }
pub fn mount_device(_args: &[String]) -> Result<(), String> { Err(NO.into()) }

/// `None` hides the cloud section: rclone mounts need WinFsp, not wired up yet.
pub fn rclone_remotes() -> Option<Vec<String>> { None }
pub fn is_mounted(_dir: &Path) -> bool { false }
pub fn cloud_mount(_remote: &str) -> Result<PathBuf, String> { Err(NO.into()) }
pub fn cloud_unmount(_dir: &Path) -> Result<(), String> { Err(NO.into()) }

/// Polls the drive list every few seconds and reports it when it changed.
pub fn watch(send: impl Fn(Scan) -> bool + Send + 'static) {
    std::thread::spawn(move || {
        let mut last = String::new();
        loop {
            let sc = super::full_scan();
            let key = format!("{:?}", sc.drives);
            if key != last { last = key; if !send(sc) { return; } }
            std::thread::sleep(std::time::Duration::from_secs(4));
        }
    });
}
