// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Windows drives: drive letters, ejecting, and connecting to shared folders.
use super::{Device, Drive, Scan};
use crate::sys::{wide_path, wide_str};
use std::{
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    sync::Mutex,
};
use windows_sys::Win32::NetworkManagement::WNet::{WNetAddConnection2W, WNetCancelConnection2W, NETRESOURCEW, RESOURCETYPE_DISK};
use windows_sys::Win32::System::IO::DeviceIoControl;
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
    out.extend(super::synced_folders());
    out
}

const NO: &str = "Not available on Windows";
pub fn mount(_dev: &str) -> Result<PathBuf, String> { Err(NO.into()) }
/// Flushes the drive, takes it offline and ejects the media.
pub fn eject(dev: &str) -> Result<(), String> {
    const LOCK: u32 = 0x0009_0018; // FSCTL_LOCK_VOLUME
    const DISMOUNT: u32 = 0x0009_0020; // FSCTL_DISMOUNT_VOLUME
    const EJECT: u32 = 0x002D_4808; // IOCTL_STORAGE_EJECT_MEDIA
    let f = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\{dev}")).map_err(|e| format!("{dev}: {e}"))?;
    let ctl = |code: u32| {
        let mut n = 0u32;
        unsafe { DeviceIoControl(f.as_raw_handle() as _, code, std::ptr::null(), 0, std::ptr::null_mut(), 0, &mut n, std::ptr::null_mut()) != 0 }
    };
    if !ctl(LOCK) { return Err("The drive is in use. Close the files on it and try again".into()); }
    if !ctl(DISMOUNT) || !ctl(EJECT) { return Err("Windows would not eject this drive".into()); }
    Ok(())
}
pub fn unmount(dev: &str) -> Result<(), String> { eject(dev) }

static SHARES: Mutex<Vec<(String, PathBuf)>> = Mutex::new(Vec::new());

/// Shares connected from here (mapped drive letters are already in the drive list).
pub fn network_mounts() -> Vec<(String, PathBuf)> { SHARES.lock().map(|s| s.clone()).unwrap_or_default() }

/// `smb://host/share` (or `\\host\share`) and WebDAV addresses, through Windows' own network client.
pub fn connect(uri: &str, user: &str, pass: &str) -> Result<(), String> {
    let remote = match uri.split_once("://") {
        None if uri.starts_with(r"\\") => uri.to_string(),
        Some(("smb", r)) => format!(r"\\{}", r.trim_end_matches('/').replace('/', "\\")),
        Some(("dav", r)) => format!("http://{r}"),
        Some(("davs", r)) => format!("https://{r}"),
        _ => return Err("Windows can connect to smb://host/share and dav:// addresses by itself".into()),
    };
    let mut name = wide_str(&remote);
    let (user_w, pass_w) = (wide_str(user), wide_str(pass));
    let mut res: NETRESOURCEW = unsafe { std::mem::zeroed() };
    res.dwType = RESOURCETYPE_DISK;
    res.lpRemoteName = name.as_mut_ptr();
    let opt = |s: &str, w: &[u16]| if s.is_empty() { std::ptr::null() } else { w.as_ptr() };
    let r = unsafe { WNetAddConnection2W(&res, opt(pass, &pass_w), opt(user, &user_w), 0) };
    if r != 0 { return Err(format!("Could not connect: {}", std::io::Error::from_raw_os_error(r as i32))); }
    let mut parts = remote.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches('\\').split(['\\', '/']);
    let (host, share) = (parts.next().unwrap_or(""), parts.next().unwrap_or("share"));
    if let Ok(mut s) = SHARES.lock() { let p = PathBuf::from(&remote); if !s.iter().any(|x| x.1 == p) { s.push((format!("{share} on {host}"), p)); } }
    Ok(())
}

pub fn disconnect(path: &Path) -> Result<(), String> {
    let name = wide_path(path);
    let r = unsafe { WNetCancelConnection2W(name.as_ptr(), 0, 0) };
    if r != 0 { return Err(format!("Could not disconnect: {}", std::io::Error::from_raw_os_error(r as i32))); }
    if let Ok(mut s) = SHARES.lock() { s.retain(|x| x.1 != path); }
    Ok(())
}

pub fn devices() -> Vec<Device> { Vec::new() }
pub fn mount_device(_args: &[String]) -> Result<(), String> { Err(NO.into()) }

/// `None` hides the cloud section: cloud folders show with the drives instead.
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
