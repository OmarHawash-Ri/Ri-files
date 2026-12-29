// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! freedesktop.org Trash: listing, restoring and emptying.
use std::{fs, path::{Path, PathBuf}, process::Command};
use super::{percent_decode, TrashItem};

pub fn trash_dir() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("Trash")
}

/// Every trash directory we should show: the home trash plus `$topdir/.Trash-$uid` (and `.Trash/$uid`) on mounted volumes.
fn roots() -> Vec<(PathBuf, Option<PathBuf>)> {
    let mut v = vec![(trash_dir(), None)];
    let uid = unsafe { libc::getuid() };
    let home_dev = std::env::var_os("HOME").and_then(|h| fs::metadata(h).ok());
    use std::os::unix::fs::MetadataExt;
    if let Ok(m) = fs::read_to_string("/proc/mounts") {
        for l in m.lines() {
            let mut f = l.split_whitespace();
            let (Some(_dev), Some(mp), Some(fst)) = (f.next(), f.next(), f.next()) else { continue };
            if matches!(fst, "proc" | "sysfs" | "devtmpfs" | "cgroup" | "cgroup2" | "devpts" | "securityfs" | "pstore" | "bpf" | "autofs" | "mqueue" | "hugetlbfs" | "debugfs" | "tracefs" | "configfs" | "fusectl" | "binfmt_misc" | "efivarfs") { continue; }
            let mp = PathBuf::from(mp.replace("\\040", " "));
            if let (Some(h), Ok(md)) = (&home_dev, fs::metadata(&mp)) { if h.dev() == md.dev() && mp != Path::new("/") { continue; } }
            for cand in [mp.join(format!(".Trash-{uid}")), mp.join(".Trash").join(uid.to_string())] {
                if cand.join("files").is_dir() && !v.iter().any(|(r, _)| r == &cand) { v.push((cand, Some(mp.clone()))); }
            }
        }
    }
    v
}

pub fn in_trash(p: &Path) -> bool {
    let s = p.to_string_lossy();
    s.contains("/Trash/files/") || s.contains("/.Trash-") || s.contains("/.Trash/")
}

pub fn list() -> Vec<TrashItem> {
    let mut out = Vec::new();
    for (t, top) in roots() {
        let Ok(rd) = fs::read_dir(t.join("files")) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let info = fs::read_to_string(t.join("info").join(format!("{name}.trashinfo"))).unwrap_or_default();
            let mut orig = String::new();
            let mut date = String::new();
            for l in info.lines() {
                if let Some(v) = l.strip_prefix("Path=") { orig = percent_decode(v); }
                if let Some(v) = l.strip_prefix("DeletionDate=") { date = v.replace('T', " "); }
            }
            let mut orig = PathBuf::from(orig);
            if orig.is_relative() { if let Some(top) = &top { orig = top.join(orig); } }
            let md = e.metadata().ok();
            out.push(TrashItem { name, file: e.path(), orig, deleted: date, is_dir: md.as_ref().map(|m| m.is_dir()).unwrap_or(false), size: md.map(|m| m.len()).unwrap_or(0), root: t.clone() });
        }
    }
    out.sort_by(|a, b| b.deleted.cmp(&a.deleted));
    out
}

/// Moves paths to the trash. Same-volume items take a fast native path (freedesktop Trash spec: an `info/*.trashinfo`
/// file plus a rename into `files/`, no process spawned); anything else goes through `gio trash`.
pub fn trash(paths: &[PathBuf]) -> Result<(), String> {
    // a big selection is split between threads; `create_new` on the info file keeps their names from colliding
    let threads = if paths.len() < 128 { 1 } else { std::thread::available_parallelism().map_or(2, |n| n.get()).min(4) };
    let one = |part: &[PathBuf]| -> Result<Vec<PathBuf>, String> {
        let mut ctx = Ctx::new(trash_dir());
        let mut fallback = Vec::new();
        for p in part {
            match ctx.trash_one(p) {
                Ok(()) => {}
                Err(Native::Unsupported) => fallback.push(p.clone()),
                Err(Native::Failed(e)) => return Err(e),
            }
        }
        Ok(fallback)
    };
    let fallback: Vec<PathBuf> = if threads == 1 { one(paths)? } else {
        let parts: Vec<_> = std::thread::scope(|s| {
            let running: Vec<_> = paths.chunks(paths.len().div_ceil(threads)).map(|c| s.spawn(move || one(c))).collect();
            running.into_iter().map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
        });
        parts.into_iter().collect::<Result<Vec<_>, _>>()?.concat()
    };
    if fallback.is_empty() { Ok(()) } else { trash_gio(&fallback) }
}

fn trash_gio(paths: &[PathBuf]) -> Result<(), String> {
    let mut c = Command::new("gio");
    c.arg("trash");
    for p in paths { c.arg(p); }
    let o = c.output().map_err(|e| format!("gio not available: {e}"))?;
    if o.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).trim().to_string()) }
}

enum Native { Unsupported, Failed(String) }

/// Per-call state: which trash directory serves which device (resolved once per volume).
struct Ctx { home: PathBuf, home_dev: Option<u64>, uid: u32, roots: std::collections::HashMap<u64, Option<(PathBuf, Option<PathBuf>)>> }

impl Ctx {
    fn new(home: PathBuf) -> Ctx {
        use std::os::unix::fs::MetadataExt;
        let _ = make_private_dirs(&home);
        let home_dev = fs::metadata(&home).ok().map(|m| m.dev());
        Ctx { home, home_dev, uid: unsafe { libc::getuid() }, roots: Default::default() }
    }

    /// (trash dir, volume top dir when the trash is a per-volume one) for the device `path` lives on.
    fn root_for(&mut self, dev: u64, path: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if let Some(r) = self.roots.get(&dev) { return r.clone(); }
        let r = if Some(dev) == self.home_dev { Some((self.home.clone(), None)) } else {
            // the volume's top directory: the highest ancestor still on the same device
            let mut top = path.parent()?.to_path_buf();
            while let Some(par) = top.parent() {
                if fs::metadata(par).ok().map(|m| m.dev()) == Some(dev) { top = par.to_path_buf(); } else { break; }
            }
            let shared = top.join(".Trash");
            let usable_shared = fs::symlink_metadata(&shared).map(|m| m.is_dir() && !m.file_type().is_symlink() && m.permissions().mode() & 0o1000 != 0).unwrap_or(false);
            let root = if usable_shared { shared.join(self.uid.to_string()) } else { top.join(format!(".Trash-{}", self.uid)) };
            if make_private_dirs(&root).is_ok() { Some((root, Some(top))) } else { None }
        };
        self.roots.insert(dev, r.clone());
        r
    }

    fn trash_one(&mut self, path: &Path) -> Result<(), Native> {
        use std::os::unix::fs::MetadataExt;
        let abs = std::path::absolute(path).map_err(|e| Native::Failed(format!("{}: {e}", path.display())))?;
        let md = fs::symlink_metadata(&abs).map_err(|e| Native::Failed(format!("{}: {e}", abs.display())))?;
        if in_trash(&abs) { return Err(Native::Unsupported); }
        let Some((root, top)) = self.root_for(md.dev(), &abs) else { return Err(Native::Unsupported) };
        let name = abs.file_name().ok_or(Native::Unsupported)?.to_string_lossy().into_owned();
        // Path= is absolute in the home trash and relative to the volume top in a per-volume one
        let recorded = match &top { Some(t) => abs.strip_prefix(t).map(|r| r.to_path_buf()).map_err(|_| Native::Unsupported)?, None => abs.clone() };
        let info_text = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", percent_encode(&recorded), now_stamp());
        let (files, infos) = (root.join("files"), root.join("info"));
        for n in 1u32.. {
            let cand = if n == 1 { name.clone() } else { format!("{name}.{n}") };
            let dest = files.join(&cand);
            if fs::symlink_metadata(&dest).is_ok() { continue; }
            let info_path = infos.join(format!("{cand}.trashinfo"));
            // create_new claims the name atomically, so two trashers can never pick the same one
            let mut f = match fs::OpenOptions::new().write(true).create_new(true).open(&info_path) {
                Ok(f) => f,
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(_) => return Err(Native::Unsupported),
            };
            use std::io::Write;
            if f.write_all(info_text.as_bytes()).is_err() { let _ = fs::remove_file(&info_path); return Err(Native::Unsupported); }
            drop(f);
            return match fs::rename(&abs, &dest) {
                Ok(()) => Ok(()),
                Err(e) => {
                    let _ = fs::remove_file(&info_path);
                    if e.raw_os_error() == Some(libc::EXDEV) { Err(Native::Unsupported) } else { Err(Native::Failed(format!("{}: {e}", abs.display()))) }
                }
            };
        }
        unreachable!()
    }
}

fn make_private_dirs(root: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    for sub in ["files", "info"] { fs::DirBuilder::new().recursive(true).mode(0o700).create(root.join(sub))?; }
    Ok(())
}

/// Percent-encodes every byte except unreserved characters and `/`, as the Trash spec asks for the `Path=` key.
fn percent_encode(p: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::new();
    for &b in p.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~' | b'/') { out.push(b as char); } else { out.push_str(&format!("%{b:02X}")); }
    }
    out
}

fn now_stamp() -> String {
    unsafe {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as libc::time_t).unwrap_or(0);
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&t, &mut tm).is_null() { return "1970-01-01T00:00:00".into(); }
        format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
    }
}

pub fn remove_info(root: &Path, name: &str) {
    let _ = fs::remove_file(root.join("info").join(format!("{name}.trashinfo")));
}

pub fn restore(item: &TrashItem) -> Result<PathBuf, String> {
    let target = crate::fsx::unique_name(item.orig.parent().unwrap_or(Path::new("/")), &item.orig.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(item.name.clone()));
    if let Some(p) = target.parent() { fs::create_dir_all(p).map_err(|e| e.to_string())?; }
    fs::rename(&item.file, &target).map_err(|e| e.to_string())?;
    remove_info(&item.root, &item.name);
    Ok(target)
}

/// Restores whatever was most recently trashed from `orig` (used by Undo).
pub fn restore_original(orig: &Path) -> Result<PathBuf, String> {
    let it = list().into_iter().find(|i| i.orig == orig).ok_or("not found in trash")?;
    restore(&it)
}

pub fn delete_forever(item: &TrashItem) -> Result<(), String> {
    if item.is_dir { fs::remove_dir_all(&item.file) } else { fs::remove_file(&item.file) }.map_err(|e| e.to_string())?;
    remove_info(&item.root, &item.name);
    Ok(())
}

pub fn empty() -> Result<(), String> {
    for it in list() { delete_forever(&it)?; }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ri-trash-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn encodes_like_the_spec() {
        assert_eq!(percent_encode(Path::new("/a b/ü#%.txt")), "/a%20b/%C3%BC%23%25.txt");
        assert_eq!(percent_decode(&percent_encode(Path::new("/x y/é+1"))), "/x y/é+1");
    }

    #[test]
    fn trashes_by_rename_and_records_the_origin() {
        let d = scratch("a");
        let home = d.join("trash");
        let f = d.join("my file.txt");
        fs::write(&f, "hi").unwrap();
        let sub = d.join("dir"); fs::create_dir_all(&sub).unwrap(); fs::write(sub.join("in.txt"), "x").unwrap();
        let mut ctx = Ctx::new(home.clone());
        assert!(ctx.trash_one(&f).is_ok() && ctx.trash_one(&sub).is_ok());
        assert!(!f.exists() && !sub.exists());
        assert_eq!(fs::read_to_string(home.join("files/my file.txt")).unwrap(), "hi");
        assert!(home.join("files/dir/in.txt").exists());
        let info = fs::read_to_string(home.join("info/my file.txt.trashinfo")).unwrap();
        assert!(info.starts_with("[Trash Info]\nPath=") && info.contains(&format!("Path={}", percent_encode(&f))) && info.contains("DeletionDate="));
        // trashing a second file with the same name keeps both
        fs::write(&f, "again").unwrap();
        assert!(ctx.trash_one(&f).is_ok());
        assert_eq!(fs::read_to_string(home.join("files/my file.txt.2")).unwrap(), "again");
        assert!(home.join("info/my file.txt.2.trashinfo").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_file_is_an_error_and_leaves_no_info_behind() {
        let d = scratch("b");
        let home = d.join("trash");
        let mut ctx = Ctx::new(home.clone());
        assert!(matches!(ctx.trash_one(&d.join("nope")), Err(Native::Failed(_))));
        assert_eq!(fs::read_dir(home.join("info")).unwrap().count(), 0);
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn symlinks_are_trashed_not_followed() {
        let d = scratch("c");
        let home = d.join("trash");
        let target = d.join("real.txt"); fs::write(&target, "t").unwrap();
        let link = d.join("link"); std::os::unix::fs::symlink(&target, &link).unwrap();
        let mut ctx = Ctx::new(home.clone());
        assert!(ctx.trash_one(&link).is_ok());
        assert!(target.exists() && fs::symlink_metadata(&link).is_err());
        assert!(fs::symlink_metadata(home.join("files/link")).unwrap().file_type().is_symlink());
        let _ = fs::remove_dir_all(&d);
    }

    /// `cargo test --release bench_trash -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_trash() {
        let d = std::env::var_os("RI_BENCH_DIR").map(PathBuf::from).unwrap_or_else(|| scratch("bench"));
        let files = d.join("src"); fs::create_dir_all(&files).unwrap();
        let paths: Vec<PathBuf> = (0..20_000).map(|i| { let p = files.join(format!("f{i:05}.txt")); fs::write(&p, "x").unwrap(); p }).collect();
        let home = d.join("trash-native");
        let mut ctx = Ctx::new(home);
        let t = std::time::Instant::now();
        for p in &paths { ctx.trash_one(p).map_err(|_| "native failed").unwrap(); }
        println!("native: 20000 files to trash in {:?}", t.elapsed());
        let paths2: Vec<PathBuf> = (0..20_000).map(|i| { let p = files.join(format!("g{i:05}.txt")); fs::write(&p, "x").unwrap(); p }).collect();
        let t = std::time::Instant::now();
        for c in paths2.chunks(200) { trash_gio(c).unwrap(); }
        println!("gio trash (200 per call, what Ri Files did before): 20000 files in {:?}", t.elapsed());
        // leave nothing of ours in a real trash
        for it in list().into_iter().filter(|i| i.orig.starts_with(&files)) { let _ = delete_forever(&it); }
        let _ = fs::remove_dir_all(&d);
    }
}
