// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! macOS Trash. Files go to the real Trash (Finder shows them). macOS does not let apps browse the Trash freely, so Ri Files
//! keeps its own list of what it put there: that list is its Trash view, and what undo and restore work from.
use super::TrashItem;
use objc2_foundation::{NSFileManager, NSString, NSURL};
use std::{fs, path::{Path, PathBuf}, sync::Mutex};

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct Rec { orig: PathBuf, file: PathBuf, deleted: String }

static LOCK: Mutex<()> = Mutex::new(());

fn journal() -> PathBuf {
    // tests and self-tests point this somewhere of their own
    std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(dirs::config_dir).unwrap_or_else(std::env::temp_dir).join("ri-files").join("trash.json")
}
fn load() -> Vec<Rec> { fs::read(journal()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default() }
fn save(v: &[Rec]) {
    let p = journal();
    if let Some(d) = p.parent() { let _ = fs::create_dir_all(d); }
    let tmp = p.with_extension("tmp");
    if serde_json::to_vec(v).ok().and_then(|b| fs::write(&tmp, b).ok()).is_some() { let _ = fs::rename(tmp, p); }
}
/// False only when we know the file has gone (Finder emptied the Trash or put it back); "not allowed to look" counts as there.
fn still_there(p: &Path) -> bool { !matches!(fs::symlink_metadata(p), Err(e) if e.kind() == std::io::ErrorKind::NotFound) }

pub fn in_trash(p: &Path) -> bool { p.components().any(|c| c.as_os_str() == ".Trash" || c.as_os_str() == ".Trashes") }

pub fn list() -> Vec<TrashItem> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut out: Vec<TrashItem> = load().into_iter().filter(|r| still_there(&r.file)).map(|r| {
        let md = fs::symlink_metadata(&r.file).ok();
        TrashItem {
            name: r.file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), orig: r.orig, deleted: r.deleted,
            is_dir: md.as_ref().is_some_and(|m| m.is_dir()), size: md.map_or(0, |m| m.len()),
            root: r.file.parent().map(Path::to_path_buf).unwrap_or_default(), file: r.file,
        }
    }).collect();
    out.sort_by(|a, b| b.deleted.cmp(&a.deleted));
    out
}

fn now() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    crate::sys::local_civil(secs).map(|c| format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", c.year, c.mon, c.day, c.hour, c.min, c.sec)).unwrap_or_default()
}

pub fn trash(paths: &[PathBuf]) -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut recs = load();
    recs.retain(|r| still_there(&r.file));
    let fm = NSFileManager::defaultManager();
    let mut failed = None;
    for p in paths {
        let abs = std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()))?;
        let url = NSURL::fileURLWithPath(&NSString::from_str(&abs.to_string_lossy()));
        let mut to = None;
        match fm.trashItemAtURL_resultingItemURL_error(&url, Some(&mut to)) {
            Ok(()) => if let Some(t) = to.and_then(|u| u.path()) { recs.push(Rec { orig: abs, file: PathBuf::from(t.to_string()), deleted: now() }); },
            Err(e) => { failed = Some(format!("{}: {}", abs.display(), e.localizedDescription())); break; }
        }
    }
    save(&recs);
    failed.map_or(Ok(()), Err)
}

fn move_back(r: &Rec) -> Result<PathBuf, String> {
    if fs::symlink_metadata(&r.orig).is_ok() { return Err(format!("{} already exists", r.orig.display())); }
    if let Some(d) = r.orig.parent() { fs::create_dir_all(d).map_err(|e| e.to_string())?; }
    fs::rename(&r.file, &r.orig).map_err(|e| if e.kind() == std::io::ErrorKind::PermissionDenied { "macOS blocked this: restore it from the Trash in Finder, or give Ri Files Full Disk Access".into() } else { e.to_string() })?;
    Ok(r.orig.clone())
}

fn take_back(pick: impl Fn(&Rec) -> bool) -> Result<PathBuf, String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut recs = load();
    let i = recs.iter().rposition(|r| pick(r) && still_there(&r.file)).ok_or("no longer in the Trash")?;
    let to = move_back(&recs[i])?;
    recs.remove(i);
    save(&recs);
    Ok(to)
}

pub fn restore(item: &TrashItem) -> Result<PathBuf, String> { take_back(|r| r.file == item.file) }
pub fn restore_original(orig: &Path) -> Result<PathBuf, String> { take_back(|r| r.orig == orig) }

pub fn delete_forever(item: &TrashItem) -> Result<(), String> {
    if item.is_dir { fs::remove_dir_all(&item.file) } else { fs::remove_file(&item.file) }.map_err(|e| e.to_string())
}

/// Removes what Ri Files put in the Trash; things trashed by other programs are left for Finder.
pub fn empty() -> Result<(), String> {
    let mut failed = None;
    for it in list() { if let Err(e) = delete_forever(&it) { failed = Some(e); } }
    failed.map_or(Ok(()), Err)
}
