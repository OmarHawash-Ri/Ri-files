// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Recursive search: file names (substring, glob, regex) and file contents.
use crate::fsx::Entry;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        mpsc::Sender,
        Arc, Condvar, Mutex,
    },
    time::Instant,
};

#[derive(Clone)]
pub struct Query { pub root: PathBuf, pub text: String, pub content: bool, pub regex: bool, pub hidden: bool, pub max: usize, pub category: String, pub recursive: bool }

pub const CATEGORIES: &[(&str, &str)] = &[
    ("", "All"),
    ("images", "Images"),
    ("videos", "Videos"),
    ("audio", "Audio"),
    ("docs", "Docs"),
    ("archives", "Archives"),
    ("code", "Code"),
];

pub fn matches_category(name: &str, is_dir: bool, cat: &str) -> bool {
    if cat.is_empty() { return true; }
    if is_dir { return false; }
    let ext = Path::new(name).extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase();
    match cat {
        "images" => matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" | "avif" | "heic" | "tiff"),
        "videos" => matches!(ext.as_str(), "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" | "flv" | "wmv"),
        "audio" => matches!(ext.as_str(), "mp3" | "flac" | "ogg" | "wav" | "m4a" | "aac" | "opus" | "wma"),
        "docs" => matches!(ext.as_str(), "pdf" | "doc" | "docx" | "odt" | "xls" | "xlsx" | "ods" | "ppt" | "pptx" | "odp" | "txt" | "md" | "rtf" | "csv" | "epub"),
        "archives" => matches!(ext.as_str(), "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "7z" | "rar" | "zst"),
        "code" => matches!(ext.as_str(), "rs" | "py" | "js" | "ts" | "tsx" | "jsx" | "c" | "h" | "cpp" | "hpp" | "go" | "java" | "kt" | "rb" | "php" | "sh" | "html" | "css" | "json" | "toml" | "yaml" | "yml" | "xml" | "sql"),
        _ => true,
    }
}

pub enum Msg { Batch(Vec<Entry>), Done { scanned: usize } }

fn glob_to_regex(g: &str) -> String {
    let mut r = String::from("(?i)^");
    for c in g.chars() {
        match c { '*' => r.push_str(".*"), '?' => r.push('.'), c => r.push_str(&regex::escape(&c.to_string())) }
    }
    r.push('$');
    r
}

pub fn spawn(q: Query, cancel: Arc<AtomicBool>, tx: Sender<Msg>, notify: crate::jobs::Notify) {
    std::thread::spawn(move || {
        let pat: Option<regex::Regex> = if q.regex {
            regex::RegexBuilder::new(&q.text).case_insensitive(true).build().ok()
        } else if q.text.contains('*') || q.text.contains('?') {
            regex::Regex::new(&glob_to_regex(&q.text)).ok()
        } else { None };
        let needle = q.text.to_lowercase();
        let search = Search { q: &q, pat, needle, cancel: &cancel, scanned: AtomicUsize::new(0), found: AtomicUsize::new(0), queue: Mutex::new((vec![q.root.clone()], 0)), more: Condvar::new() };
        // folders are read side by side: no index to build or keep, so no memory is held between searches
        let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
        std::thread::scope(|s| {
            for _ in 0..workers {
                let (search, tx, notify) = (&search, tx.clone(), notify.clone());
                s.spawn(move || search.work(&tx, &notify));
            }
        });
        let _ = tx.send(Msg::Done { scanned: search.scanned.load(Relaxed) });
        notify();
    });
}

/// What the search threads share. `queue` is (folders waiting to be read, folders being read right now).
struct Search<'a> {
    q: &'a Query,
    pat: Option<regex::Regex>,
    needle: String,
    cancel: &'a AtomicBool,
    scanned: AtomicUsize,
    found: AtomicUsize,
    queue: Mutex<(Vec<PathBuf>, usize)>,
    more: Condvar,
}

impl Search<'_> {
    fn over(&self) -> bool { self.cancel.load(Relaxed) || self.found.load(Relaxed) >= self.q.max }

    /// The next folder to read; `None` once nothing is waiting and nobody can add more.
    fn next(&self) -> Option<PathBuf> {
        let mut g = self.queue.lock().unwrap();
        loop {
            if self.over() { return None; }
            if let Some(d) = g.0.pop() { g.1 += 1; return Some(d); }
            if g.1 == 0 { return None; }
            g = self.more.wait(g).unwrap();
        }
    }

    fn work(&self, tx: &Sender<Msg>, notify: &crate::jobs::Notify) {
        let mut batch = Vec::new();
        let mut sent = Instant::now();
        while let Some(d) = self.next() {
            let mut subs = Vec::new();
            let mut seen = 0;
            for e in fs::read_dir(&d).into_iter().flatten().flatten() {
                let file_name = e.file_name();
                let name = file_name.to_string_lossy();
                if !self.q.hidden && name.starts_with('.') { continue; }
                let Ok(ft) = e.file_type() else { continue };
                seen += 1;
                if self.q.recursive && ft.is_dir() && !ft.is_symlink() {
                    let sub = e.path();
                    if !pseudo(&self.q.root, &sub) { subs.push(sub); }
                }
                if !matches_category(&name, ft.is_dir(), &self.q.category) { continue; }
                let name_hit = !self.q.content && (self.q.text.is_empty() || match &self.pat { Some(re) => re.is_match(&name), None => contains_fold(&name, &self.needle) });
                if name_hit || (self.q.content && ft.is_file() && content_hit(&e.path(), &self.needle)) {
                    if self.found.fetch_add(1, Relaxed) >= self.q.max { break; }
                    if let Some(en) = Entry::from_path(&e.path()) { batch.push(en); }
                }
                if batch.len() >= 100 { let _ = tx.send(Msg::Batch(std::mem::take(&mut batch))); notify(); sent = Instant::now(); }
                if self.over() { break; }
            }
            self.scanned.fetch_add(seen, Relaxed);
            // a few finds in a long search still show up while it runs
            if !batch.is_empty() && sent.elapsed().as_millis() > 100 { let _ = tx.send(Msg::Batch(std::mem::take(&mut batch))); notify(); sent = Instant::now(); }
            let mut g = self.queue.lock().unwrap();
            g.0.append(&mut subs);
            g.1 -= 1;
            drop(g);
            self.more.notify_all();
        }
        self.more.notify_all();
        if !batch.is_empty() { let _ = tx.send(Msg::Batch(batch)); notify(); }
    }
}

/// The kernel's own views of itself are not files anyone is looking for, unless the search starts inside one.
fn pseudo(root: &Path, dir: &Path) -> bool {
    cfg!(unix) && ["/proc", "/sys", "/dev"].iter().any(|p| dir == Path::new(p) && !root.starts_with(p))
}

/// Case-insensitive "contains"; plain ASCII, the usual case, is compared without building a lowercased copy.
fn contains_fold(name: &str, needle: &str) -> bool {
    if name.is_ascii() && needle.is_ascii() {
        let n = needle.as_bytes();
        n.is_empty() || name.as_bytes().windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
    } else {
        name.to_lowercase().contains(needle)
    }
}

fn content_hit(p: &Path, needle: &str) -> bool {
    let Ok(m) = fs::metadata(p) else { return false };
    if m.len() > 8 * 1024 * 1024 { return false; }
    let Ok(mut f) = fs::File::open(p) else { return false };
    let mut buf = Vec::new();
    if f.by_ref().take(8 * 1024 * 1024).read_to_end(&mut buf).is_err() { return false; }
    if buf.iter().take(2048).any(|&b| b == 0) { return false; }
    String::from_utf8_lossy(&buf).to_lowercase().contains(needle)
}
