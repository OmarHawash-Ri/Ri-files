// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! "Show in folder" requests and single-instance hand-off. Linux: the `org.freedesktop.FileManager1` D-Bus service
//! (`fmservice_unix.rs`). Windows: a per-user named pipe (`fmservice_win.rs`).
use std::path::PathBuf;

#[derive(Debug)]
pub enum Req { Folders(Vec<PathBuf>), Items(Vec<PathBuf>), Props(Vec<PathBuf>) }

/// A location sent by another program: `file:///a/b`, `file://localhost/a/b`, or a plain absolute path.
/// Percent-escapes are decoded to raw bytes so names that are not valid UTF-8 survive.
#[cfg(unix)]
pub fn parse_uri(u: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let u = u.trim();
    let rest = if let Some(r) = u.strip_prefix("file://") { if r.starts_with('/') { r } else { &r[r.find('/')?..] } } else if u.starts_with('/') { u } else { return None };
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let b = rest.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() + 0 + 1 && i + 2 <= b.len() - 1 {
            if let Ok(v) = u8::from_str_radix(&rest[i + 1..i + 3], 16) { out.push(v); i += 3; continue; }
        }
        out.push(b[i]);
        i += 1;
    }
    if out.is_empty() { None } else { Some(PathBuf::from(std::ffi::OsString::from_vec(out))) }
}

/// A location sent by another program: `file:///C:/a/b`, `file://localhost/C:/a/b`, or a plain `C:\a\b` path.
#[cfg(windows)]
pub fn parse_uri(u: &str) -> Option<PathBuf> {
    let u = u.trim();
    let rest = match u.strip_prefix("file://") {
        Some(r) => r.strip_prefix("localhost").unwrap_or(r),
        None => { let b = u.as_bytes(); if b.len() >= 3 && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') { u } else { return None } }
    };
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let dec = crate::trash::percent_decode(rest);
    let b = dec.as_bytes();
    let s = if b.len() >= 3 && b[0] == b'/' && b[2] == b':' { &dec[1..] } else { &dec[..] };
    if s.is_empty() { None } else { Some(PathBuf::from(s.replace('/', "\\"))) }
}

#[cfg(unix)]
pub fn to_uri(p: &std::path::Path) -> String {
    let mut s = String::from("file://");
    for b in p.to_string_lossy().bytes() { if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { s.push(b as char) } else { s.push_str(&format!("%{b:02X}")) } }
    s
}

#[cfg(windows)]
pub fn to_uri(p: &std::path::Path) -> String {
    let mut s = String::from("file:///");
    for b in p.to_string_lossy().replace('\\', "/").bytes() { if b.is_ascii_alphanumeric() || b"/-_.~:".contains(&b) { s.push(b as char) } else { s.push_str(&format!("%{b:02X}")) } }
    s
}

#[cfg(unix)]
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_what_other_programs_send() {
        assert_eq!(parse_uri("file:///home/a/My%20File.txt"), Some(PathBuf::from("/home/a/My File.txt")));
        assert_eq!(parse_uri("file://localhost/tmp/x"), Some(PathBuf::from("/tmp/x")));
        assert_eq!(parse_uri("/tmp/plain path"), Some(PathBuf::from("/tmp/plain path")));
        assert_eq!(parse_uri("file:///tmp/a%23b%25c"), Some(PathBuf::from("/tmp/a#b%c")));
        assert_eq!(parse_uri("file:///tmp/ends%2"), Some(PathBuf::from("/tmp/ends%2")));
        assert_eq!(parse_uri("file:///tmp/q?x=1"), Some(PathBuf::from("/tmp/q")));
        assert_eq!(parse_uri("https://example.com/x"), None);
        assert_eq!(parse_uri("file://"), None);
        assert_eq!(parse_uri(""), None);
        // round trip with what we send ourselves
        let p = PathBuf::from("/tmp/ünï code/ä b+c.txt");
        assert_eq!(parse_uri(&to_uri(&p)), Some(p));
    }
}

/// The lines a second launch sends to the running window.
#[cfg(any(windows, target_os = "macos"))]
fn parse_lines(text: &str) -> Vec<Req> {
    let (mut folders, mut items) = (vec![], vec![]);
    for l in text.lines() {
        match l.split_once('\t') { Some(("F", p)) => folders.push(PathBuf::from(p)), Some(("I", p)) => items.push(PathBuf::from(p)), _ => {} }
    }
    let mut v = vec![];
    if !folders.is_empty() { v.push(Req::Folders(folders)); }
    if !items.is_empty() { v.push(Req::Items(items)); }
    v
}

#[cfg(all(unix, not(target_os = "macos")))]
#[path = "fmservice_unix.rs"]
mod imp;
#[cfg(target_os = "macos")]
#[path = "fmservice_mac.rs"]
mod imp;
#[cfg(windows)]
#[path = "fmservice_win.rs"]
mod imp;
pub use imp::*;
