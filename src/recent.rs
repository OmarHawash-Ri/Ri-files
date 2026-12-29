// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! "Recent files" and "Recent folders": what the desktop recorded in `recently-used.xbel` (KDE/GTK apps, Okular, Kate …)
//! plus everything opened through Ri Files itself.
use crate::{config::Config, fsx::Entry};
use std::path::PathBuf;

pub const FILES: &str = "recent:///files";
pub const FOLDERS: &str = "recent:///folders";

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}

/// "2026-12-09T21:11:42.627000Z" -> unix seconds.
fn parse_iso(s: &str) -> i64 {
    let n: Vec<i64> = s.split(|c: char| !c.is_ascii_digit()).filter(|x| !x.is_empty()).take(6).filter_map(|x| x.parse().ok()).collect();
    if n.len() < 6 { return 0; }
    days_from_civil(n[0], n[1], n[2]) * 86400 + n[3] * 3600 + n[4] * 60 + n[5]
}

fn xbel() -> Vec<(PathBuf, i64)> {
    let Some(p) = dirs::data_dir().map(|d| d.join("recently-used.xbel")) else { return vec![] };
    let Ok(txt) = std::fs::read_to_string(p) else { return vec![] };
    let re = regex::Regex::new(r#"<bookmark\s[^>]*?href="file://([^"]+)"[^>]*?visited="([^"]+)""#).unwrap();
    re.captures_iter(&txt).map(|c| (PathBuf::from(crate::trash::percent_decode(&c[1])), parse_iso(&c[2]))).collect()
}

fn mtime_of(p: &std::path::Path) -> i64 {
    std::fs::metadata(p).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Remember a file opened from Ri Files (newest first).
pub fn note_file(cfg: &mut Config, p: &std::path::Path) {
    let s = p.to_string_lossy().into_owned();
    cfg.recent_files.retain(|x| x != &s);
    cfg.recent_files.insert(0, s);
    cfg.recent_files.truncate(60);
}

fn entry(p: PathBuf, when: i64) -> Option<Entry> {
    let mut e = Entry::from_path(&p)?;
    e.mtime = when;
    Some(e)
}

pub fn files(cfg: &Config) -> Vec<Entry> {
    let mut best: std::collections::HashMap<PathBuf, i64> = Default::default();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    for (i, s) in cfg.recent_files.iter().enumerate() { best.insert(PathBuf::from(s), now - i as i64); }
    for (p, t) in xbel() { let e = best.entry(p).or_insert(0); if t > *e { *e = t; } }
    let mut v: Vec<(PathBuf, i64)> = best.into_iter().filter(|(p, _)| p.is_file()).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v.truncate(150);
    v.into_iter().filter_map(|(p, t)| entry(p, t)).collect()
}

pub fn folders(cfg: &Config) -> Vec<Entry> {
    let mut best: std::collections::HashMap<PathBuf, i64> = Default::default();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    for (i, s) in cfg.recent.iter().enumerate() { best.insert(PathBuf::from(s), now - i as i64); }
    for (p, t) in xbel() {
        let Some(d) = p.parent().map(|d| d.to_path_buf()) else { continue };
        if Some(&d) == dirs::home_dir().as_ref() { continue; }
        let e = best.entry(d).or_insert(0);
        if t > *e { *e = t; }
    }
    let mut v: Vec<(PathBuf, i64)> = best.into_iter().filter(|(p, _)| p.is_dir()).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v.truncate(100);
    let _ = mtime_of;
    v.into_iter().filter_map(|(p, t)| entry(p, t)).collect()
}
