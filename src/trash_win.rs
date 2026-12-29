// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Windows Recycle Bin. UNTESTED: written against `windows-sys`, never compiled or run (no Windows toolchain on the dev machine).
//! Trashing and "Empty Trash" go through the shell; listing, restoring and undo-of-delete are not implemented yet
//! (the shell's Recycle Bin is a COM namespace, not a folder), so the in-app Trash view is empty on Windows.
use super::TrashItem;
use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::Shell::{
    SHEmptyRecycleBinW, SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FO_DELETE, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHFILEOPSTRUCTW,
};

pub fn in_trash(p: &Path) -> bool {
    p.components().any(|c| c.as_os_str().eq_ignore_ascii_case("$Recycle.Bin"))
}

pub fn list() -> Vec<TrashItem> { Vec::new() }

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

pub fn restore(_item: &TrashItem) -> Result<PathBuf, String> { Err("Restoring from the Recycle Bin is not supported yet; use Explorer".into()) }
pub fn restore_original(_orig: &Path) -> Result<PathBuf, String> { Err("Undoing a delete is not supported on Windows yet; restore from the Recycle Bin in Explorer".into()) }
pub fn delete_forever(item: &TrashItem) -> Result<(), String> {
    if item.is_dir { std::fs::remove_dir_all(&item.file) } else { std::fs::remove_file(&item.file) }.map_err(|e| e.to_string())
}

pub fn empty() -> Result<(), String> {
    let hr = unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND) };
    if hr >= 0 { Ok(()) } else { Err(format!("could not empty the Recycle Bin (HRESULT {hr:#x})")) }
}
