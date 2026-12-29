// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! macOS drives: what is mounted under /Volumes, `diskutil` to eject, Finder to connect to servers.
use super::{Device, Drive, Scan};
use std::{
    path::{Path, PathBuf},
    process::Command,
};

pub fn scan() -> Vec<Drive> {
    let network: Vec<PathBuf> = network_mounts().into_iter().map(|(_, p)| p).collect();
    let mut at = vec![(String::new(), PathBuf::from("/"), false)];
    for e in std::fs::read_dir("/Volumes").into_iter().flatten().flatten() {
        let p = e.path();
        // the startup disk appears here as a link to "/"
        if std::fs::symlink_metadata(&p).is_ok_and(|m| m.is_symlink()) { at[0].0 = e.file_name().to_string_lossy().into_owned(); continue; }
        if !network.contains(&p) { at.push((e.file_name().to_string_lossy().into_owned(), p, true)); }
    }
    let mut out: Vec<Drive> = at.into_iter().map(|(label, p, removable)| {
        let (free, total) = crate::sys::free_space(&p).unwrap_or((0, 0));
        let label = if label.is_empty() { "Macintosh HD".into() } else { label };
        Drive { label, dev: p.to_string_lossy().into_owned(), mount: Some(p), size: total, used: total.saturating_sub(free), removable }
    }).collect();
    out.extend(super::synced_folders());
    out
}

fn diskutil(args: &[&str]) -> Result<(), String> {
    let o = Command::new("/usr/sbin/diskutil").args(args).output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stdout).trim().to_string()) }
}

pub fn mount(dev: &str) -> Result<PathBuf, String> { diskutil(&["mount", dev])?; Ok(PathBuf::from(dev)) }
pub fn unmount(dev: &str) -> Result<(), String> { diskutil(&["unmount", dev]) }
pub fn eject(dev: &str) -> Result<(), String> { diskutil(&["eject", dev]) }

/// Lines of `mount` like `//user@host/share on /Volumes/share (smbfs, …)`.
fn parse_mounts(txt: &str) -> Vec<(String, PathBuf)> {
    txt.lines().filter_map(|l| {
        let (src, rest) = l.split_once(" on ")?;
        let (at, kind) = rest.rsplit_once(" (")?;
        let kind = kind.split([',', ')']).next()?;
        if !["smbfs", "nfs", "webdav", "afpfs", "ftp"].contains(&kind) { return None; }
        let host = src.trim_start_matches("http://").trim_start_matches("https://").trim_start_matches('/');
        let host = host.rsplit_once('@').map_or(host, |(_, h)| h).split(['/', ':']).next()?;
        let name = Path::new(at).file_name()?.to_string_lossy().into_owned();
        Some((format!("{name} on {host}"), PathBuf::from(at)))
    }).collect()
}

pub fn network_mounts() -> Vec<(String, PathBuf)> {
    Command::new("/sbin/mount").output().map(|o| parse_mounts(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
}

/// Finder mounts the share (asking for the password itself) and it shows up under /Volumes.
pub fn connect(uri: &str, user: &str, _pass: &str) -> Result<(), String> {
    let (scheme, rest) = uri.split_once("://").ok_or("Use an address like smb://host/share")?;
    let scheme = match scheme { "smb" | "nfs" | "afp" | "ftp" => scheme, "dav" => "http", "davs" => "https", "http" | "https" => scheme, _ => return Err("macOS cannot connect to this kind of server by itself".into()) };
    let rest = if user.is_empty() || rest.contains('@') { rest.to_string() } else { format!("{user}@{rest}") };
    let host = rest.split('/').next().unwrap_or("").rsplit('@').next().unwrap_or("").to_string();
    let before = network_mounts().len();
    let o = Command::new("/usr/bin/open").arg(format!("{scheme}://{rest}")).output().map_err(|e| e.to_string())?;
    if !o.status.success() { return Err(String::from_utf8_lossy(&o.stderr).trim().to_string()); }
    for _ in 0..120 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let now = network_mounts();
        if now.len() > before || now.iter().any(|(l, _)| l.ends_with(&host)) { return Ok(()); }
    }
    Err("Nothing was mounted. Finish signing in with Finder, then look under Network".into())
}

pub fn disconnect(path: &Path) -> Result<(), String> { diskutil(&["unmount", &path.to_string_lossy()]) }

const NO: &str = "Not available on macOS";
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

#[cfg(test)]
mod tests {
    #[test]
    fn reads_network_mounts() {
        let m = super::parse_mounts("/dev/disk3s1 on / (apfs, local)\n//me@nas.local/photos on /Volumes/photos (smbfs, nodev)\n");
        assert_eq!(m, vec![("photos on nas.local".to_string(), std::path::PathBuf::from("/Volumes/photos"))]);
    }
}
