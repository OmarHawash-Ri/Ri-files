// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Windows Recycle Bin: deleting through the shell; listing, restoring and undo through the `trash` crate.
use super::TrashItem;
use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::Shell::{
    SHEmptyRecycleBinW, SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHFILEOPSTRUCTW,
};

pub fn in_trash(p: &Path) -> bool {
    p.components().any(|c| c.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"))
}

fn entries() -> Vec<trash::TrashItem> { trash::os_limited::list().unwrap_or_default() }

pub fn list() -> Vec<TrashItem> {
    let mut out: Vec<TrashItem> = entries().into_iter().map(|t| {
        let file = PathBuf::from(&t.id);
        let md = std::fs::symlink_metadata(&file).ok();
        let deleted = crate::sys::local_civil(t.time_deleted).map(|c| format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", c.year, c.mon, c.day, c.hour, c.min, c.sec)).unwrap_or_default();
        TrashItem {
            name: t.name.to_string_lossy().into_owned(), orig: t.original_path(), deleted,
            is_dir: md.as_ref().is_some_and(|m| m.is_dir()), size: md.map_or(0, |m| m.len()),
            root: file.parent().map(Path::to_path_buf).unwrap_or_default(), file,
        }
    }).collect();
    out.sort_by(|a, b| b.deleted.cmp(&a.deleted));
    out
}

fn find(item: &TrashItem) -> Result<trash::TrashItem, String> {
    entries().into_iter().find(|t| item.file.as_os_str() == t.id.as_os_str()).ok_or_else(|| "no longer in the Recycle Bin".into())
}

fn put_back(t: trash::TrashItem) -> Result<PathBuf, String> {
    let to = t.original_path();
    trash::os_limited::restore_all([t]).map_err(|e| e.to_string())?;
    Ok(to)
}

/// Sends the paths to the Recycle Bin (SHFileOperationW with FOF_ALLOWUNDO), without confirmation or error dialogs.
pub fn trash(paths: &[PathBuf]) -> Result<(), String> {
    if paths.is_empty() { return Ok(()); }
    // pFrom is a list of NUL-terminated absolute paths ended by an extra NUL
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        let abs = std::path::absolute(p).map_err(|e| format!("{}: {e}", p.display()))?;
        from.extend(crate::sys::wide_path(&abs));
    }
    from.push(0);
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI) as u16;
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 { Err(format!("could not move to the Recycle Bin (error {r:#x})")) }
    else if op.fAnyOperationsAborted != 0 { Err("cancelled".into()) }
    else { Ok(()) }
}

pub fn restore(item: &TrashItem) -> Result<PathBuf, String> { put_back(find(item)?) }

/// One spelling for a path: Windows may name a folder by its short alias (RUNNER~1) in one place and in full in another.
fn same_key(p: &Path) -> String {
    let full = match (p.parent().and_then(|d| std::fs::canonicalize(d).ok()), p.file_name()) { (Some(d), Some(n)) => d.join(n), _ => p.to_path_buf() };
    full.to_string_lossy().trim_start_matches(r"\\?\").to_lowercase()
}

/// Brings back the latest thing deleted from `orig` (undo of a delete).
pub fn restore_original(orig: &Path) -> Result<PathBuf, String> {
    let want = same_key(orig);
    let t = entries().into_iter().filter(|t| same_key(&t.original_path()) == want).max_by_key(|t| t.time_deleted);
    put_back(t.ok_or_else(|| format!("{} is not in the Recycle Bin", orig.display()))?)
}

pub fn delete_forever(item: &TrashItem) -> Result<(), String> { trash::os_limited::purge_all([find(item)?]).map_err(|e| e.to_string()) }

pub fn empty() -> Result<(), String> {
    let hr = unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) };
    if hr >= 0 { Ok(()) } else { Err(format!("could not empty the Recycle Bin (HRESULT {hr:#x})")) }
}
