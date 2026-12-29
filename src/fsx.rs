// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Directory listing, sorting and formatting helpers.
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{channel, Receiver},
    time::Instant,
};

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_link: bool,
    pub size: u64,
    pub mtime: i64,
    pub mode: u32,
    pub hidden: bool,
    pub ext: String,
}

impl Entry {
    pub fn from_path(path: &Path) -> Option<Entry> {
        let lm = fs::symlink_metadata(path).ok()?;
        let name = path.file_name()?.to_string_lossy().into_owned();
        Some(make_entry(name, path.to_path_buf(), &lm))
    }
}

/// A real file extension: short, no spaces ("ת.ז חאלד הואש" has a dot but no extension).
pub fn valid_ext(e: &str) -> bool { !e.is_empty() && e.chars().count() <= 12 && e.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '+')) }

fn ext_of(name: &str, is_dir: bool) -> String {
    if is_dir { return String::new(); }
    Path::new(name).extension().map(|e| e.to_string_lossy().to_lowercase()).filter(|e| valid_ext(e)).unwrap_or_default()
}

fn make_entry(name: String, path: PathBuf, lm: &fs::Metadata) -> Entry {
    let is_link = lm.file_type().is_symlink();
    let (is_dir, size, mtime, mode) = if is_link {
        match fs::metadata(&path) {
            Ok(m) => (m.is_dir(), m.len(), crate::sys::meta_mtime(&m), crate::sys::meta_mode(&m)),
            Err(_) => (false, 0, crate::sys::meta_mtime(lm), crate::sys::meta_mode(lm)),
        }
    } else {
        (lm.is_dir(), lm.len(), crate::sys::meta_mtime(lm), crate::sys::meta_mode(lm))
    };
    let ext = ext_of(&name, is_dir);
    Entry { hidden: name.starts_with('.') || crate::sys::meta_hidden(lm), name, path, is_dir, is_link, size, mtime, mode, ext }
}

pub struct Listing {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub ms: u128,
    pub error: Option<String>,
    /// The entries are already folders first, then by name.
    pub sorted: bool,
}

/// Lists a directory (or a directory inside an archive). Large folders are stat'ed on several threads.
pub fn list_dir(dir: &Path) -> Listing {
    let t = Instant::now();
    let done = |entries, error| Listing { dir: dir.to_path_buf(), entries, ms: t.elapsed().as_millis(), error, sorted: false };
    if let Some((arch, inner)) = crate::archive::split(dir) {
        return match crate::archive::list(&arch, &inner) {
            Ok(entries) => done(entries, None),
            Err(e) => done(vec![], Some(e)),
        };
    }
    let rd = match fs::read_dir(dir) {
        Ok(r) => r,
        Err(e) => return done(vec![], Some(e.to_string())),
    };
    let entries = stat_all(rd);
    if entries.len() <= BIG { return done(entries, None); }
    Listing { sorted: true, ..done(presort(entries), None) }
}

/// What a folder load sends to its tab.
pub enum Load {
    /// Everything at once.
    Full(Listing),
    /// A big folder's names, sorted and ready to show; `Details` (or `Full`, if the folder changed meanwhile) follows.
    Names(Listing),
    /// Sizes and dates for the entries of `Names`, in the same order.
    Details(Vec<Detail>),
}

pub struct Detail { pub size: u64, pub mtime: i64, pub mode: u32, pub hidden: bool }

impl Entry {
    /// True until the `Details` for this entry have arrived.
    pub fn pending(&self) -> bool { self.mode == 0 && self.mtime == 0 && self.size == 0 }
}

/// Loads a folder. With `names_first`, a big one is sent as `Names` and then `Details`, so that its rows can be on
/// screen before any file has been looked at individually.
pub fn load(dir: &Path, names_first: bool, send: impl Fn(Load)) {
    #[cfg(target_os = "linux")]
    if names_first {
        if let Some((names, fd)) = big::list_names(dir) {
            // the tab takes the entries over, so keep what looking them up needs
            let items: Vec<(PathBuf, bool)> = par_map(&names.entries, |e| (e.path.clone(), e.is_link));
            send(Load::Names(names));
            // a file that is gone by now has no details: read the folder again
            if let Some(all) = par_map(&items, |(p, link)| big::detail(&fd, p, *link)).into_iter().collect::<Option<Vec<_>>>() { send(Load::Details(all)); return; }
        }
    }
    let _ = names_first;
    send(Load::Full(list_dir(dir)));
}

/// Reading big folders straight from `getdents64`: std's `DirEntry` allocates for every item, which costs more than
/// the kernel calls themselves.
#[cfg(target_os = "linux")]
mod big {
    use super::*;
    use std::{ffi::OsStr, fs::File, os::fd::AsRawFd, os::unix::ffi::OsStrExt};

    /// `head` is the start of the name key, which settles most comparisons; the whole key is `keys[key]` of part `part`.
    struct Key { file: bool, head: u128, key: (u32, u32), part: u32, item: u32 }

    /// The sorted names of a big folder (and the open folder); `None` when it is small or cannot be read this way.
    /// Workers build and sort entries while the folder is still being read, so only a merge is left at the end.
    pub fn list_names(dir: &Path) -> Option<(Listing, File)> {
        let t = Instant::now();
        let f = File::open(dir).ok()?;
        // Some(empty) at the end of the folder
        let read = || -> Option<Vec<u8>> {
            let mut b = vec![0u8; 1 << 16];
            let n = unsafe { libc::syscall(libc::SYS_getdents64, f.as_raw_fd(), b.as_mut_ptr(), b.len()) };
            b.truncate(usize::try_from(n).ok()?);
            Some(b)
        };
        let first = [read()?, read()?, read()?];
        if first[2].is_empty() { return None; }
        let (tx, rx) = channel::<Vec<u8>>();
        let rx = std::sync::Mutex::new(rx);
        for b in first { let _ = tx.send(b); }
        let parts: Option<Vec<_>> = std::thread::scope(|s| {
            let workers: Vec<_> = (0..threads().min(4) as u32).map(|w| { let rx = &rx; s.spawn(move || build(dir, rx, w)) }).collect();
            let ok = loop {
                match read() { Some(b) if b.is_empty() => break true, Some(b) => { let _ = tx.send(b); } None => break false }
            };
            drop(tx);
            let parts = workers.into_iter().map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect();
            ok.then_some(parts)
        });
        let (mut order, mut keys, mut items) = (vec![], vec![], vec![]);
        for (o, k, i) in parts? { order.extend(o); keys.push(k); items.push(i); }
        order.sort_by(|a: &Key, b: &Key| compare(a, &keys[a.part as usize], b, &keys[b.part as usize]));
        let entries = order.iter().filter_map(|k| items[k.part as usize][k.item as usize].take()).collect();
        Some((Listing { dir: dir.to_path_buf(), entries, ms: t.elapsed().as_millis(), error: None, sorted: true }, f))
    }

    fn compare(a: &Key, ka: &[u8], b: &Key, kb: &[u8]) -> std::cmp::Ordering {
        let whole = |k: &Key| k.key.0 as usize..(k.key.0 + k.key.1) as usize;
        (a.file, a.head).cmp(&(b.file, b.head)).then_with(|| ka[whole(a)].cmp(&kb[whole(b)]))
    }

    /// One worker: turns raw directory blocks into entries and sorted keys until there are no more.
    fn build(dir: &Path, rx: &std::sync::Mutex<Receiver<Vec<u8>>>, part: u32) -> (Vec<Key>, Vec<u8>, Vec<Option<Entry>>) {
        let (mut order, mut keys, mut items) = (vec![], vec![], vec![]);
        loop {
            let next = rx.lock().unwrap().recv();
            let Ok(block) = next else { break };
            // struct linux_dirent64: inode (8 bytes), offset (8), record length (2), type (1), name (NUL-terminated)
            let mut at = 0;
            while at + 19 < block.len() {
                let len = u16::from_ne_bytes([block[at + 16], block[at + 17]]) as usize;
                let kind = block[at + 18];
                let raw = &block[at + 19..(at + len).min(block.len())];
                let raw = &raw[..raw.iter().position(|&c| c == 0).unwrap_or(raw.len())];
                at += len.max(19);
                if raw == b"." || raw == b".." { continue; }
                let e = entry(dir, raw, kind);
                let start = keys.len();
                name_key_into(&e.name, &mut keys);
                let key = &keys[start..];
                let mut head = [0u8; 16];
                let n = key.len().min(16);
                head[..n].copy_from_slice(&key[..n]);
                order.push(Key { file: !e.is_dir, head: u128::from_be_bytes(head), key: (start as u32, key.len() as u32), part, item: items.len() as u32 });
                items.push(Some(e));
            }
        }
        order.sort_by(|a, b| compare(a, &keys, b, &keys));
        (order, keys, items)
    }

    /// What the directory itself says about an item. Only links, and file systems that give no type, need a closer look.
    fn entry(dir: &Path, raw: &[u8], kind: u8) -> Entry {
        let name = String::from_utf8_lossy(raw).into_owned();
        let mut path = PathBuf::with_capacity(dir.as_os_str().len() + 1 + raw.len());
        path.push(dir);
        path.push(OsStr::from_bytes(raw));
        let is_link = match kind { libc::DT_UNKNOWN => fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()), k => k == libc::DT_LNK };
        let is_dir = if is_link || kind == libc::DT_UNKNOWN { path.is_dir() } else { kind == libc::DT_DIR };
        let ext = ext_of(&name, is_dir);
        Entry { hidden: name.starts_with('.'), name, path, is_dir, is_link, size: 0, mtime: 0, mode: 0, ext }
    }

    /// Size, date and mode of one item of the open folder `f`; `None` when it no longer exists.
    pub fn detail(f: &File, path: &Path, is_link: bool) -> Option<Detail> {
        if is_link {
            let e = make_entry(String::new(), path.to_path_buf(), &fs::symlink_metadata(path).ok()?);
            return Some(Detail { size: e.size, mtime: e.mtime, mode: e.mode, hidden: false });
        }
        let name = std::ffi::CString::new(path.file_name()?.as_bytes()).ok()?;
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        if unsafe { libc::fstatat(f.as_raw_fd(), name.as_ptr(), &mut st, libc::AT_SYMLINK_NOFOLLOW) } != 0 { return None; }
        Some(Detail { size: st.st_size as u64, mtime: st.st_mtime as i64, mode: st.st_mode as u32, hidden: false })
    }
}

/// Above this many items, work is split across threads.
const BIG: usize = 4000;

/// Turns directory entries into `Entry`s. In a big folder the stat calls run on several threads while the
/// directory is still being read.
fn stat_all(rd: fs::ReadDir) -> Vec<Entry> {
    let make = |de: &fs::DirEntry| -> Option<Entry> {
        let lm = de.metadata().ok()?;
        Some(make_entry(de.file_name().to_string_lossy().into_owned(), de.path(), &lm))
    };
    let mut it = rd.flatten();
    let first: Vec<_> = it.by_ref().take(BIG).collect();
    if first.len() < BIG { return first.iter().filter_map(make).collect(); }
    let (tx, rx) = channel::<(usize, Vec<fs::DirEntry>)>();
    let rx = std::sync::Mutex::new(rx);
    let mut done: Vec<(usize, Vec<Entry>)> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads()).map(|_| s.spawn(|| {
            let mut out = vec![];
            loop {
                let next = rx.lock().unwrap().recv();
                let Ok((n, batch)) = next else { break out };
                out.push((n, batch.iter().filter_map(make).collect::<Vec<_>>()));
            }
        })).collect();
        let mut batch = first;
        let mut n = 0;
        while !batch.is_empty() {
            let _ = tx.send((n, batch));
            n += 1;
            batch = it.by_ref().take(1000).collect();
        }
        drop(tx);
        workers.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    done.sort_by_key(|(n, _)| *n);
    done.into_iter().flat_map(|(_, v)| v).collect()
}

/// Puts a big listing in the default order (folders first, by name) on the listing thread, so that
/// the UI thread's sort only has to confirm it.
fn presort(entries: Vec<Entry>) -> Vec<Entry> {
    let mut keys: Vec<(usize, bool, Vec<u8>)> = par_map(&(0..entries.len()).collect::<Vec<_>>(), |&i| (i, !entries[i].is_dir, name_key(&entries[i].name)));
    par_sort_by(&mut keys, |a, b| a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2)));
    let mut old: Vec<Option<Entry>> = entries.into_iter().map(Some).collect();
    keys.iter().filter_map(|k| old[k.0].take()).collect()
}

type Prefetch = Option<(PathBuf, Receiver<Load>)>;
static PREFETCH: std::sync::Mutex<Prefetch> = std::sync::Mutex::new(None);

/// Starts loading the folder the window will open on, while the window and GPU context are still being created.
pub fn prefetch(dir: PathBuf, names_first: bool) {
    let (tx, rx) = channel();
    *PREFETCH.lock().unwrap() = Some((dir.clone(), rx));
    std::thread::spawn(move || load(&dir, names_first, |l| { let _ = tx.send(l); }));
}

/// `load`, or what `prefetch` already started for this folder.
pub fn load_or_prefetched(dir: &Path, names_first: bool, send: impl Fn(Load)) {
    let early = { let mut p = PREFETCH.lock().unwrap(); if p.as_ref().is_some_and(|(d, _)| d == dir) { p.take() } else { None } };
    match early { Some((_, rx)) => rx.into_iter().for_each(send), None => load(dir, names_first, send) }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SortKey { Name, Size, Modified, Kind }

pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    let (mut a, mut b) = (a, b);
    loop {
        let (Some(x), Some(y)) = (a.chars().next(), b.chars().next()) else { return (!a.is_empty()).cmp(&!b.is_empty()) };
        if x.is_ascii_digit() && y.is_ascii_digit() {
            let ((na, ra), (nb, rb)) = (split_digits(a), split_digits(b));
            let o = na.len().cmp(&nb.len()).then_with(|| na.cmp(nb));
            if o != Equal { return o; }
            (a, b) = (ra, rb);
        } else {
            if x != y {
                let o = x.to_lowercase().cmp(y.to_lowercase());
                if o != Equal { return o; }
            }
            (a, b) = (&a[x.len_utf8()..], &b[y.len_utf8()..]);
        }
    }
}

/// The leading run of digits without its leading zeros, and what follows it.
fn split_digits(s: &str) -> (&str, &str) {
    let n = s.bytes().position(|c| !c.is_ascii_digit()).unwrap_or(s.len());
    (s[..n].trim_start_matches('0'), &s[n..])
}

/// Bytes that order like `natural_cmp`, built once per name so that sorting a big folder only compares bytes.
pub fn name_key(name: &str) -> Vec<u8> {
    let mut k = Vec::with_capacity(name.len() + 8);
    name_key_into(name, &mut k);
    k
}

fn name_key_into(name: &str, k: &mut Vec<u8>) {
    let mut rest = name;
    while let Some(c) = rest.chars().next() {
        if c.is_ascii_digit() {
            // '0' keeps a number where digits sort among other characters; then its length, then its digits
            let (digits, after) = split_digits(rest);
            k.push(b'0');
            k.extend_from_slice(&(digits.len() as u16).to_be_bytes());
            k.extend_from_slice(digits.as_bytes());
            rest = after;
        } else {
            if c.is_ascii() { k.push(c.to_ascii_lowercase() as u8); } else { for l in c.to_lowercase() { k.extend_from_slice(l.encode_utf8(&mut [0; 4]).as_bytes()); } }
            rest = &rest[c.len_utf8()..];
        }
    }
}

fn threads() -> usize { std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8) }

/// `items.map(f)`, on several threads when there are many.
pub fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    if items.len() <= 4000 { return items.iter().map(f).collect(); }
    let f = &f;
    std::thread::scope(|s| {
        let hs: Vec<_> = items.chunks(items.len().div_ceil(threads())).map(|c| s.spawn(move || c.iter().map(f).collect::<Vec<_>>())).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap_or_else(|e| std::panic::resume_unwind(e))).collect()
    })
}

/// Stable sort, on several threads when there are many: sorted chunks, which the last pass only has to merge.
pub fn par_sort_by<T: Send>(v: &mut [T], by: impl Fn(&T, &T) -> std::cmp::Ordering + Sync) {
    if v.len() > 4000 {
        let (by, chunk) = (&by, v.len().div_ceil(threads()));
        std::thread::scope(|s| { for c in v.chunks_mut(chunk) { s.spawn(move || c.sort_by(by)); } });
    }
    v.sort_by(by);
}

pub fn sort_entries(v: &mut [Entry], key: SortKey, asc: bool, folders_first: bool) {
    v.sort_by(|a, b| {
        if folders_first && a.is_dir != b.is_dir { return b.is_dir.cmp(&a.is_dir); }
        let o = match key {
            SortKey::Name => natural_cmp(&a.name, &b.name),
            SortKey::Size => a.size.cmp(&b.size).then_with(|| natural_cmp(&a.name, &b.name)),
            SortKey::Modified => a.mtime.cmp(&b.mtime).then_with(|| natural_cmp(&a.name, &b.name)),
            SortKey::Kind => a.ext.cmp(&b.ext).then_with(|| natural_cmp(&a.name, &b.name)),
        };
        if asc { o } else { o.reverse() }
    });
}

// ---------- formatting ----------
pub fn human_size(n: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut f = n as f64;
    let mut i = 0;
    while f >= 1024.0 && i < 4 { f /= 1024.0; i += 1; }
    if i == 0 { format!("{n} B") } else { format!("{:.1} {}", f, U[i]) }
}

pub fn format_time(secs: i64) -> String {
    if secs == 0 { return String::new(); }
    match crate::sys::local_civil(secs) {
        Some(c) => format!("{:04}-{:02}-{:02} {:02}:{:02}", c.year, c.mon, c.day, c.hour, c.min),
        None => String::new(),
    }
}

/// (year, month 1-12) of a timestamp in local time; (0, 0) when unknown.
pub fn year_month(secs: i64) -> (i32, u32) {
    if secs == 0 { return (0, 0); }
    crate::sys::local_civil(secs).map(|c| (c.year, c.mon)).unwrap_or((0, 0))
}

pub fn month_label((y, m): (i32, u32)) -> String {
    const N: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    if y == 0 || !(1..=12).contains(&m) { return "Unknown date".into(); }
    format!("{} {}", N[m as usize - 1], y)
}

/// "just now", "10 seconds ago", "12 hours ago"; older than a day: the date and time.
pub fn format_rel(secs: i64) -> String {
    if secs == 0 { return String::new(); }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let d = now - secs;
    if d >= 86_400 || d < -60 { return format_time(secs); }
    let d = d.max(0);
    let plural = |n: i64, u: &str| format!("{n} {u}{} ago", if n == 1 { "" } else { "s" });
    if d < 5 { "just now".into() } else if d < 60 { plural(d, "second") } else if d < 3600 { plural(d / 60, "minute") } else { plural(d / 3600, "hour") }
}

pub fn kind_name(e: &Entry) -> String {
    if e.is_dir { return "Folder".into(); }
    if e.ext.is_empty() { return "File".into(); }
    let label = match e.ext.as_str() {
        "txt" | "md" | "log" => "Text Document".to_string(),
        "pdf" => "PDF Document".to_string(),
        "zip" | "7z" | "rar" | "tar" | "gz" | "xz" | "zst" | "bz2" | "tgz" => format!("{} Archive", e.ext.to_uppercase()),
        x => format!("{} File", x.to_uppercase()),
    };
    label
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Media { Image, Video, Audio, Text, Archive, Pdf, Code, Other }

pub fn media_kind(e: &Entry) -> Media {
    if e.is_dir { return Media::Other; }
    match e.ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" | "tif" | "tiff" | "avif" | "heic" => Media::Image,
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "wmv" | "flv" | "m4v" => Media::Video,
        "mp3" | "flac" | "wav" | "ogg" | "opus" | "m4a" | "aac" => Media::Audio,
        "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "xz" | "zst" | "bz2" | "iso" | "jar" | "apk" | "deb" | "rpm" => Media::Archive,
        "pdf" => Media::Pdf,
        "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "hpp" | "go" | "java" | "sh" | "json" | "toml" | "yaml" | "yml" | "html" | "css" | "xml" | "lua" | "rb" | "php" | "qml" | "cs" | "kt" | "sql" => Media::Code,
        "txt" | "md" | "log" | "ini" | "conf" | "cfg" | "csv" | "desktop" | "service" => Media::Text,
        _ => Media::Other,
    }
}

pub fn parent_of(p: &Path) -> Option<PathBuf> {
    if let Some((arch, inner)) = crate::archive::split(p) {
        return if inner.is_empty() { arch.parent().map(|p| p.to_path_buf()) } else {
            let mut ip = PathBuf::from(&inner);
            ip.pop();
            Some(crate::archive::join(&arch, &ip.to_string_lossy()))
        };
    }
    p.parent().map(|p| p.to_path_buf())
}

pub fn unique_name(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() && fs::symlink_metadata(&first).is_err() { return first; }
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| name.to_string());
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for i in 2.. {
        let c = dir.join(format!("{stem} ({i}){ext}"));
        if fs::symlink_metadata(&c).is_err() { return c; }
    }
    unreachable!()
}

pub fn dir_size(path: &Path, cancel: &std::sync::atomic::AtomicBool) -> (u64, u64, u64) {
    use std::sync::atomic::Ordering::Relaxed;
    let (mut bytes, mut files, mut dirs) = (0u64, 0u64, 0u64);
    let mut stack = vec![path.to_path_buf()];
    while let Some(d) = stack.pop() {
        if cancel.load(Relaxed) { break; }
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() { dirs += 1; stack.push(e.path()); } else { files += 1; bytes += m.len(); }
        }
    }
    (bytes, files, dirs)
}

pub fn free_space(path: &Path) -> Option<(u64, u64)> { crate::sys::free_space(path) }

/// Current git branch (or short commit) when `dir` is inside a repository.
pub fn git_branch(dir: &Path) -> Option<String> {
    let mut cur = Some(dir);
    while let Some(d) = cur {
        let g = d.join(".git");
        if g.is_dir() {
            let head = fs::read_to_string(g.join("HEAD")).ok()?;
            let head = head.trim();
            return Some(head.strip_prefix("ref: refs/heads/").map(|b| b.to_string()).unwrap_or_else(|| head.chars().take(8).collect()));
        }
        if g.is_file() { return Some("worktree".into()); }
        cur = d.parent();
    }
    None
}
