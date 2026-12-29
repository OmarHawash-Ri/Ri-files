// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Small platform layer: local time, disk space, and the file metadata that differs between Unix and Windows.
//! The Unix half is the original libc code, moved here unchanged. The Windows half has not been compiled or run
//! (see CHANGELOG): it is written against the `windows-sys` signatures.
use std::{fs::Metadata, path::Path};

/// Broken-down local time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Civil { pub year: i32, pub mon: u32, pub day: u32, pub hour: u32, pub min: u32, pub sec: u32 }

/// Hands memory freed after listing a huge folder back to the system (glibc otherwise keeps it for reuse).
pub fn release_free_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    std::thread::spawn(|| unsafe { libc::malloc_trim(0); });
}

#[cfg(unix)]
mod imp {
    use super::*;

    pub fn local_civil(secs: i64) -> Option<Civil> {
        unsafe {
            let t = secs as libc::time_t;
            let mut tm: libc::tm = std::mem::zeroed();
            if libc::localtime_r(&t, &mut tm).is_null() { return None; }
            Some(Civil { year: tm.tm_year + 1900, mon: tm.tm_mon as u32 + 1, day: tm.tm_mday as u32, hour: tm.tm_hour as u32, min: tm.tm_min as u32, sec: tm.tm_sec as u32 })
        }
    }

    /// Wall-clock time in the local timezone to seconds since the epoch.
    pub fn civil_to_epoch(y: i64, m: i64, d: i64, hh: i64, mm: i64, ss: i64) -> i64 {
        unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            tm.tm_year = (y - 1900) as i32; tm.tm_mon = (m - 1) as i32; tm.tm_mday = d as i32;
            tm.tm_hour = hh as i32; tm.tm_min = mm as i32; tm.tm_sec = ss as i32; tm.tm_isdst = -1;
            libc::mktime(&mut tm) as i64
        }
    }

    pub fn free_space(path: &Path) -> Option<(u64, u64)> {
        use std::{ffi::CString, os::unix::ffi::OsStrExt};
        let c = CString::new(path.as_os_str().as_bytes()).ok()?;
        unsafe {
            let mut s: libc::statvfs = std::mem::zeroed();
            if libc::statvfs(c.as_ptr(), &mut s) != 0 { return None; }
            Some((s.f_bavail as u64 * s.f_frsize as u64, s.f_blocks as u64 * s.f_frsize as u64))
        }
    }

    pub fn meta_mtime(m: &Metadata) -> i64 { use std::os::unix::fs::MetadataExt; m.mtime() }
    pub fn meta_mode(m: &Metadata) -> u32 { use std::os::unix::fs::MetadataExt; m.mode() }
    pub fn meta_hidden(_m: &Metadata) -> bool { false }

    /// (label, timestamp) rows for the Properties dialog.
    pub fn meta_times(m: &Metadata) -> Vec<(&'static str, i64)> {
        use std::os::unix::fs::MetadataExt;
        vec![("Modified", m.mtime()), ("Accessed", m.atime()), ("Changed", m.ctime())]
    }

    /// "user:group".
    pub fn meta_owner(m: &Metadata) -> Option<String> {
        use std::os::unix::fs::MetadataExt;
        Some(format!("{}:{}", user_name(m.uid()), group_name(m.gid())))
    }

    fn user_name(uid: u32) -> String {
        unsafe {
            let p = libc::getpwuid(uid);
            if p.is_null() { return uid.to_string(); }
            std::ffi::CStr::from_ptr((*p).pw_name).to_string_lossy().into_owned()
        }
    }
    fn group_name(gid: u32) -> String {
        unsafe {
            let p = libc::getgrgid(gid);
            if p.is_null() { return gid.to_string(); }
            std::ffi::CStr::from_ptr((*p).gr_name).to_string_lossy().into_owned()
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use windows_sys::Win32::{
        Foundation::{FILETIME, SYSTEMTIME},
        System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime},
    };

    /// 100 ns ticks between 1601-01-01 and 1970-01-01.
    const EPOCH_DIFF: i64 = 116_444_736_000_000_000;

    /// NUL-terminated UTF-16 for Win32 calls.
    pub fn wide_path(p: &Path) -> Vec<u16> { use std::os::windows::ffi::OsStrExt; p.as_os_str().encode_wide().chain(std::iter::once(0)).collect() }
    pub fn wide_str(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }

    pub fn local_civil(secs: i64) -> Option<Civil> {
        let ticks = secs.checked_mul(10_000_000)?.checked_add(EPOCH_DIFF)?;
        if ticks < 0 { return None; }
        let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        unsafe {
            let mut utc: SYSTEMTIME = std::mem::zeroed();
            let mut loc: SYSTEMTIME = std::mem::zeroed();
            if FileTimeToSystemTime(&ft, &mut utc) == 0 { return None; }
            if SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut loc) == 0 { return None; }
            Some(Civil { year: loc.wYear as i32, mon: loc.wMonth as u32, day: loc.wDay as u32, hour: loc.wHour as u32, min: loc.wMinute as u32, sec: loc.wSecond as u32 })
        }
    }

    pub fn civil_to_epoch(y: i64, m: i64, d: i64, hh: i64, mm: i64, ss: i64) -> i64 {
        unsafe {
            let loc = SYSTEMTIME { wYear: y as u16, wMonth: m as u16, wDayOfWeek: 0, wDay: d as u16, wHour: hh as u16, wMinute: mm as u16, wSecond: ss as u16, wMilliseconds: 0 };
            let mut utc: SYSTEMTIME = std::mem::zeroed();
            let mut ft: FILETIME = std::mem::zeroed();
            if TzSpecificLocalTimeToSystemTime(std::ptr::null(), &loc, &mut utc) == 0 { return 0; }
            if SystemTimeToFileTime(&utc, &mut ft) == 0 { return 0; }
            let ticks = ((ft.dwHighDateTime as i64) << 32) | ft.dwLowDateTime as i64;
            (ticks - EPOCH_DIFF) / 10_000_000
        }
    }

    pub fn free_space(path: &Path) -> Option<(u64, u64)> {
        use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
        let w = wide_path(path);
        let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(w.as_ptr(), &mut avail, &mut total, &mut free) } == 0 { return None; }
        Some((avail, total))
    }

    fn unix_secs(t: std::io::Result<std::time::SystemTime>) -> i64 {
        match t.ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()) { Some(d) => d.as_secs() as i64, None => 0 }
    }

    pub fn meta_mtime(m: &Metadata) -> i64 { unix_secs(m.modified()) }
    /// Windows has no mode bits: read-only maps to 0444, everything else to 0644 (0755 for folders), so sorting and display keep working.
    pub fn meta_mode(m: &Metadata) -> u32 {
        if m.is_dir() { 0o755 } else if m.permissions().readonly() { 0o444 } else { 0o644 }
    }
    pub fn meta_hidden(m: &Metadata) -> bool {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x2 != 0 // FILE_ATTRIBUTE_HIDDEN
    }
    pub fn meta_times(m: &Metadata) -> Vec<(&'static str, i64)> {
        vec![("Created", unix_secs(m.created())), ("Modified", unix_secs(m.modified())), ("Accessed", unix_secs(m.accessed()))]
    }
    pub fn meta_owner(_m: &Metadata) -> Option<String> { None }
}

/// A command that runs `line` through the platform shell (`sh -c`, or `cmd /C` on Windows).
pub fn shell(line: &str) -> std::process::Command {
    #[cfg(unix)]
    { let mut c = std::process::Command::new("sh"); c.arg("-c").arg(line).arg("sh"); c }
    #[cfg(windows)]
    { let mut c = std::process::Command::new("cmd"); c.arg("/C").arg(line); c }
}

pub use imp::*;
