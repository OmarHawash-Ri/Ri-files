// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Block devices (lsblk + udisks) and network mounts (GVfs).
use super::{cloud_dir, full_scan, parse_devices, Device, Drive, Scan};
use std::{path::PathBuf, process::{Command, Stdio}};

pub fn scan() -> Vec<Drive> {
    let o = Command::new("lsblk").args(["-J", "-b", "-o", "NAME,LABEL,SIZE,FSTYPE,MOUNTPOINT,RM,TYPE,PATH,FSUSED,HOTPLUG"]).output();
    let Ok(o) = o else { return vec![] };
    let Ok(v) = serde_json::from_slice::<serde_json::Value>(&o.stdout) else { return vec![] };
    let mut out = Vec::new();
    fn walk(n: &serde_json::Value, out: &mut Vec<Drive>) {
        let s = |k: &str| n.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let num = |k: &str| n.get(k).and_then(|x| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok()))).unwrap_or(0);
        let ty = s("type");
        let fst = s("fstype");
        let mp = s("mountpoint");
        // disk images attached as loop devices (USB stick images, ISOs) count as removable drives; snap/system images do not
        let image = ty == "loop" && fst != "squashfs" && fst != "erofs";
        if (ty == "part" || ty == "disk" || ty == "crypt" || ty == "lvm" || image) && !fst.is_empty() && fst != "swap" && fst != "crypto_LUKS" && fst != "LVM2_member" && !mp.starts_with("/boot") && !mp.starts_with("/snap") {
            let dev = s("path");
            let label = if !s("label").is_empty() { s("label") } else { format!("{} ({})", crate::fsx::human_size(num("size")), dev.trim_start_matches("/dev/")) };
            out.push(Drive {
                label, dev, mount: if mp.is_empty() || mp == "[SWAP]" { None } else { Some(PathBuf::from(mp)) }, size: num("size"), used: num("fsused"),
                removable: image || n.get("rm").map(|x| x.as_bool().unwrap_or(false) || x.as_str() == Some("1")).unwrap_or(false) || n.get("hotplug").map(|x| x.as_bool().unwrap_or(false) || x.as_str() == Some("1")).unwrap_or(false),
            });
        }
        if let Some(ch) = n.get("children").and_then(|c| c.as_array()) { for c in ch { walk(c, out); } }
    }
    if let Some(arr) = v.get("blockdevices").and_then(|b| b.as_array()) { for n in arr { walk(n, &mut out); } }
    out
}

fn udisks_mount(dev: &str, fstype: Option<&str>) -> Result<PathBuf, String> {
    let mut c = Command::new("udisksctl");
    c.args(["mount", "-b", dev]);
    if let Some(t) = fstype { c.args(["-t", t]); }
    let o = c.output().map_err(|e| e.to_string())?;
    let s = String::from_utf8_lossy(&o.stdout).to_string();
    if !o.status.success() { return Err(String::from_utf8_lossy(&o.stderr).trim().trim_start_matches("Error mounting ").to_string()); }
    s.rsplit(" at ").next().map(|p| PathBuf::from(p.trim().trim_end_matches('.'))).ok_or("mounted".into())
}

fn fstype_of(dev: &str) -> String {
    Command::new("lsblk").args(["-no", "FSTYPE", dev]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

/// Mounts through udisks (no root, no terminal). A dirty NTFS volume (unsafe removal, Windows fast-start) is refused by the kernel
/// ntfs3 driver, so fall back to the ntfs-3g helper which mounts it read-write anyway.
pub fn mount(dev: &str) -> Result<PathBuf, String> {
    match udisks_mount(dev, None) {
        Ok(p) => Ok(p),
        Err(e) => {
            if fstype_of(dev) == "ntfs" { if let Ok(p) = udisks_mount(dev, Some("ntfs")) { return Ok(p); } }
            Err(e)
        }
    }
}

pub fn unmount(dev: &str) -> Result<(), String> {
    let o = Command::new("udisksctl").args(["unmount", "-b", dev]).output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

pub fn eject(dev: &str) -> Result<(), String> {
    unmount(dev).ok();
    // a disk image has no power to switch off: detach the loop device instead
    let what = if dev.starts_with("/dev/loop") { "loop-delete" } else { "power-off" };
    let o = Command::new("udisksctl").args([what, "-b", dev]).output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

// ---------- network ----------
pub fn gvfs_root() -> PathBuf { PathBuf::from(format!("/run/user/{}/gvfs", unsafe { libc::getuid() })) }

pub fn network_mounts() -> Vec<(String, PathBuf)> {
    std::fs::read_dir(gvfs_root()).map(|rd| rd.flatten().map(|e| {
        let n = e.file_name().to_string_lossy().into_owned();
        let label = n.replacen(':', " ", 1).replace("host=", "").replace(",user=", " @ ");
        (label, e.path())
    }).collect()).unwrap_or_default()
}

/// Mounts sftp://, ftp://, smb:// ... through GVfs. Credentials are piped to `gio mount`.
pub fn connect(uri: &str, user: &str, pass: &str) -> Result<(), String> {
    use std::io::Write;
    let mut c = Command::new("gio").args(["mount", uri]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    if let Some(mut si) = c.stdin.take() {
        let _ = write!(si, "{user}\n\n{pass}\n");
    }
    let o = c.wait_with_output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("connection failed").to_string()) }
}

pub fn disconnect(path: &std::path::Path) -> Result<(), String> {
    let n = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    // sftp:host=h,user=u -> sftp://u@h/
    let (scheme, rest) = n.split_once(':').unwrap_or(("", ""));
    let mut host = String::new();
    let mut user = String::new();
    for kv in rest.split(',') {
        if let Some(v) = kv.strip_prefix("host=") { host = v.to_string(); }
        if let Some(v) = kv.strip_prefix("user=") { user = v.to_string(); }
    }
    let uri = if user.is_empty() { format!("{scheme}://{host}/") } else { format!("{scheme}://{user}@{host}/") };
    let o = Command::new("gio").args(["mount", "-u", &uri]).output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

/// Phones and cameras GVfs knows about but has not mounted yet (MTP / PTP).
pub fn devices() -> Vec<Device> {
    let Ok(o) = Command::new("gio").args(["mount", "-l", "-i"]).output() else { return vec![] };
    parse_devices(&String::from_utf8_lossy(&o.stdout))
}

pub fn mount_device(args: &[String]) -> Result<(), String> {
    let o = Command::new("gio").arg("mount").args(args).output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

// ---------- cloud drives through rclone (Google Drive, OneDrive, Dropbox, S3 …) ----------
pub fn rclone_remotes() -> Option<Vec<String>> {
    let o = Command::new("rclone").arg("listremotes").output().ok()?;
    Some(String::from_utf8_lossy(&o.stdout).lines().map(|l| l.trim().to_string()).filter(|l| l.ends_with(':')).collect())
}

pub fn is_mounted(dir: &std::path::Path) -> bool {
    std::fs::read_to_string("/proc/mounts").map(|m| m.lines().any(|l| l.split_whitespace().nth(1).map(|p| p.replace("\\040", " ") == dir.to_string_lossy()).unwrap_or(false))).unwrap_or(false)
}

pub fn cloud_mount(remote: &str) -> Result<PathBuf, String> {
    let dir = cloud_dir(remote);
    if is_mounted(&dir) { return Ok(dir); }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let o = Command::new("rclone").args(["mount", remote]).arg(&dir).args(["--daemon", "--vfs-cache-mode", "writes", "--dir-cache-time", "2m"]).output().map_err(|e| e.to_string())?;
    if !o.status.success() { return Err(format!("rclone: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("mount failed"))); }
    for _ in 0..60 { if is_mounted(&dir) { return Ok(dir); } std::thread::sleep(std::time::Duration::from_millis(250)); }
    Err("the cloud drive did not mount in time".into())
}

pub fn cloud_unmount(dir: &std::path::Path) -> Result<(), String> {
    for tool in ["fusermount3", "fusermount"] {
        if let Ok(o) = Command::new(tool).arg("-u").arg(dir).output() { if o.status.success() { return Ok(()); } }
    }
    Err("could not unmount (is something still using it?)".into())
}

/// Names under /sys/class/block: a cheap directory read that changes the moment a drive is plugged in or pulled out.
fn block_names() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir("/sys/class/block").map(|r| r.flatten().map(|e| {
        let mut name = e.file_name().to_string_lossy().into_owned();
        // loop devices exist before anything is attached to them, so the name alone does not show a disk image arriving
        if e.path().join("loop/backing_file").exists() { name.push('+'); }
        name
    }).collect()).unwrap_or_default();
    v.sort();
    v
}

/// Rescans block devices when the mount table changes (kernel signals it on /proc/self/mounts), when a drive is plugged in or
/// pulled out (checked every 1.5 s with one small directory read), else every 30 s.
/// Removable drives that show up unmounted are mounted automatically, once per plug-in.
pub fn watch(send: impl Fn(Scan) -> bool + Send + 'static) {
    std::thread::spawn(move || {
        use std::os::unix::io::AsRawFd;
        use std::time::{Duration, Instant};
        let file = std::fs::File::open("/proc/self/mounts").ok();
        let mut tried: std::collections::HashSet<String> = std::collections::HashSet::new();
        let mut blocks = block_names();
        loop {
            let mut sc = full_scan();
            tried.retain(|d| sc.drives.iter().any(|x| &x.dev == d));
            let mut mounted_any = false;
            for d in sc.drives.clone() {
                if d.removable && d.mount.is_none() && tried.insert(d.dev.clone()) {
                    match mount(&d.dev) {
                        Ok(p) => { sc.events.push((format!("{} mounted at {}", d.label, p.display()), false)); mounted_any = true; }
                        // the desktop (or another file manager) got there first: that is fine
                        Err(e) if e.contains("already mounted") || e.contains("AlreadyMounted") => mounted_any = true,
                        Err(e) => sc.events.push((format!("Could not mount {}: {e}", d.label), true)),
                    }
                }
            }
            if mounted_any { sc.drives = scan(); }
            if !send(sc) { return; }
            let since = Instant::now();
            loop {
                let mounts_changed = match &file {
                    Some(f) => { let mut p = libc::pollfd { fd: f.as_raw_fd(), events: libc::POLLERR | libc::POLLPRI, revents: 0 }; unsafe { libc::poll(&mut p, 1, 1_500) > 0 } }
                    None => { std::thread::sleep(Duration::from_millis(1_500)); false }
                };
                if mounts_changed { std::thread::sleep(Duration::from_millis(400)); break; }
                let now = block_names();
                // give udev a moment to read the new drive's label and file system
                if now != blocks { blocks = now; std::thread::sleep(Duration::from_millis(700)); break; }
                if since.elapsed() >= Duration::from_secs(30) { break; }
            }
        }
    });
}
