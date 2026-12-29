// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Archives that open like folders. Virtual path form: `/path/to/a.zip!/inner/dir`.
use crate::fsx::Entry;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufReader, Read},
    path::{Path, PathBuf},
    process::Command,
};

pub const EXTS: &[&str] = &["zip", "jar", "apk", "tar", "tgz", "gz", "xz", "zst", "bz2", "7z", "rar", "iso", "deb", "rpm", "cbz"];

pub fn is_archive(p: &Path) -> bool {
    let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if n.ends_with(".tar.gz") || n.ends_with(".tar.xz") || n.ends_with(".tar.zst") || n.ends_with(".tar.bz2") { return true; }
    p.extension().map(|e| EXTS.contains(&e.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)
}

pub fn join(arch: &Path, inner: &str) -> PathBuf {
    PathBuf::from(format!("{}!/{}", arch.display(), inner.trim_matches('/')))
}

/// Splits a virtual path into (archive file, inner path without leading slash).
pub fn split(p: &Path) -> Option<(PathBuf, String)> {
    let s = p.to_string_lossy();
    let i = s.find("!/").or_else(|| s.strip_suffix('!').map(|x| x.len()))?;
    let arch = PathBuf::from(&s[..i]);
    if !arch.is_file() || !is_archive(&arch) { return None; }
    let inner = s[i..].trim_start_matches('!').trim_matches('/').to_string();
    Some((arch, inner))
}

struct Raw { path: String, size: u64, mtime: i64, dir: bool }

/// Zip and 7z store local wall-clock time, so convert it with the local timezone rules.
fn civil_to_epoch(y: i64, m: i64, d: i64, hh: i64, mm: i64, ss: i64) -> i64 { crate::sys::civil_to_epoch(y, m, d, hh, mm, ss) }

fn is_tar(p: &Path) -> bool {
    let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    [".tar", ".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.zst", ".tar.bz2", ".tbz2"].iter().any(|e| n.ends_with(e))
}
fn is_7z(p: &Path) -> bool { p.extension().is_some_and(|e| e.eq_ignore_ascii_case("7z")) }
fn open_7z(p: &Path) -> Result<sevenz_rust2::ArchiveReader<File>, String> {
    sevenz_rust2::ArchiveReader::open(p, sevenz_rust2::Password::empty()).map_err(|e| format!("cannot read archive: {e}"))
}
fn is_zip(p: &Path) -> bool {
    let e = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    matches!(e.as_str(), "zip" | "jar" | "apk" | "cbz")
}
fn tar_reader(p: &Path) -> io::Result<Box<dyn Read>> {
    let f = BufReader::new(File::open(p)?);
    let n = p.to_string_lossy().to_lowercase();
    Ok(if n.ends_with(".gz") || n.ends_with(".tgz") { Box::new(flate2::read::GzDecoder::new(f)) }
    else if n.ends_with(".xz") || n.ends_with(".txz") { Box::new(lzma_rust2::XzReader::new(f, true)) }
    else if n.ends_with(".zst") { Box::new(ruzstd::decoding::StreamingDecoder::new(f).map_err(|e| io::Error::other(e.to_string()))?) }
    else if n.ends_with(".bz2") || n.ends_with(".tbz2") { Box::new(bzip2::read::MultiBzDecoder::new(f)) }
    else { Box::new(f) })
}

fn read_all(arch: &Path) -> Result<Vec<Raw>, String> {
    let mut out = Vec::new();
    if is_zip(arch) {
        let mut z = zip::ZipArchive::new(BufReader::new(File::open(arch).map_err(|e| e.to_string())?)).map_err(|e| e.to_string())?;
        for i in 0..z.len() {
            let Ok(f) = z.by_index(i) else { continue };
            let mt = f.last_modified().map(|d| civil_to_epoch(d.year() as i64, d.month() as i64, d.day() as i64, d.hour() as i64, d.minute() as i64, d.second() as i64)).unwrap_or(0);
            out.push(Raw { path: f.name().unwrap_or_default().trim_end_matches('/').to_string(), size: f.size(), mtime: mt, dir: f.is_dir() });
        }
    } else if is_tar(arch) {
        let mut t = tar::Archive::new(tar_reader(arch).map_err(|e| e.to_string())?);
        for e in t.entries().map_err(|e| e.to_string())?.flatten() {
            let p = e.path().map(|p| p.to_string_lossy().trim_start_matches("./").trim_end_matches('/').to_string()).unwrap_or_default();
            if p.is_empty() { continue; }
            out.push(Raw { path: p, size: e.header().size().unwrap_or(0), mtime: e.header().mtime().unwrap_or(0) as i64, dir: e.header().entry_type().is_dir() });
        }
    } else if is_7z(arch) {
        for f in &open_7z(arch)?.archive().files {
            let mt = if f.has_last_modified_date { std::time::SystemTime::from(f.last_modified_date).duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) } else { 0 };
            out.push(Raw { path: f.name().replace('\\', "/").trim_end_matches('/').to_string(), size: f.size, mtime: mt, dir: f.is_directory() });
        }
    } else {
        let o = Command::new("7z").args(["l", "-slt", "-ba"]).arg(arch).output().map_err(|_| "7z is needed to open this archive".to_string())?;
        if !o.status.success() { return Err("cannot read archive".into()); }
        let txt = String::from_utf8_lossy(&o.stdout);
        for block in txt.split("\n\n") {
            let (mut path, mut size, mut dir, mut mt) = (None, 0u64, false, 0i64);
            for l in block.lines() {
                if let Some(v) = l.strip_prefix("Path = ") { path = Some(v.to_string()); }
                else if let Some(v) = l.strip_prefix("Size = ") { size = v.trim().parse().unwrap_or(0); }
                else if let Some(v) = l.strip_prefix("Folder = ") { dir = v.trim() == "+"; }
                else if let Some(v) = l.strip_prefix("Attributes = ") { if v.starts_with('D') { dir = true; } }
                else if let Some(v) = l.strip_prefix("Modified = ") {
                    let n: Vec<i64> = v.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse().ok()).collect();
                    if n.len() >= 6 { mt = civil_to_epoch(n[0], n[1], n[2], n[3], n[4], n[5]); }
                }
            }
            if let Some(p) = path { out.push(Raw { path: p.trim_end_matches('/').to_string(), size, mtime: mt, dir }); }
        }
    }
    Ok(out)
}

pub fn list(arch: &Path, inner: &str) -> Result<Vec<Entry>, String> {
    let raw = read_all(arch)?;
    let prefix = if inner.is_empty() { String::new() } else { format!("{inner}/") };
    let mut kids: BTreeMap<String, Entry> = BTreeMap::new();
    for r in raw {
        let Some(rest) = r.path.strip_prefix(&prefix) else { continue };
        if rest.is_empty() { continue; }
        let (name, is_dir) = match rest.split_once('/') { Some((n, _)) => (n.to_string(), true), None => (rest.to_string(), r.dir) };
        let ext = if is_dir { String::new() } else { Path::new(&name).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() };
        let e = kids.entry(name.clone()).or_insert_with(|| Entry {
            path: join(arch, &format!("{prefix}{name}")), hidden: name.starts_with('.'), name, is_dir, is_link: false, size: 0, mtime: r.mtime, mode: 0o644, ext,
        });
        if rest.find('/').is_none() { e.size = r.size; e.mtime = r.mtime; }
    }
    Ok(kids.into_values().collect())
}

/// Extracts entries (inner paths) of `arch` into `dest`. An empty `inners` slice extracts everything.
/// Returns what was created. Nothing already in `dest` is overwritten: a clashing name gets a number.
pub fn extract(arch: &Path, inners: &[String], dest: &Path) -> Result<Vec<PathBuf>, String> {
    if fs::symlink_metadata(dest).is_err() {
        unpack(arch, inners, dest)?;
        if inners.is_empty() { return Ok(vec![dest.to_path_buf()]); }
        return Ok(inners.iter().filter_map(|i| Path::new(i).file_name().map(|b| dest.join(b))).collect());
    }
    // the folder already has things in it: unpack beside them, then move each new item to a free name
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let stage = dest.join(format!(".ri-extract-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let move_out = || -> Result<Vec<PathBuf>, String> {
        unpack(arch, inners, &stage)?;
        let mut made = vec![];
        for e in fs::read_dir(&stage).map_err(|e| e.to_string())?.flatten() {
            let to = crate::fsx::unique_name(dest, &e.file_name().to_string_lossy());
            fs::rename(e.path(), &to).map_err(|e| e.to_string())?;
            made.push(to);
        }
        Ok(made)
    };
    let made = move_out();
    let _ = fs::remove_dir_all(&stage);
    made
}

/// Unpacks into a folder that is new or private to this call.
fn unpack(arch: &Path, inners: &[String], dest: &Path) -> Result<(), String> {
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    let want = |name: &str| -> Option<String> {
        if inners.is_empty() { return Some(name.to_string()); }
        for i in inners {
            if name == i || name.starts_with(&format!("{i}/")) {
                let base = Path::new(i).file_name().map(|b| b.to_string_lossy().into_owned()).unwrap_or_default();
                return Some(format!("{base}{}", &name[i.len()..]));
            }
        }
        None
    };
    let write = |rel: &str, dir: bool, rd: &mut dyn Read| -> Result<(), String> {
        let rel = Path::new(rel);
        if rel.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::RootDir)) { return Ok(()); }
        let target = dest.join(rel);
        if dir { return fs::create_dir_all(&target).map_err(|e| e.to_string()); }
        if let Some(p) = target.parent() { fs::create_dir_all(p).map_err(|e| e.to_string())?; }
        let mut f = File::create(&target).map_err(|e| e.to_string())?;
        io::copy(rd, &mut f).map_err(|e| e.to_string())?;
        Ok(())
    };
    if is_zip(arch) {
        let mut z = zip::ZipArchive::new(BufReader::new(File::open(arch).map_err(|e| e.to_string())?)).map_err(|e| e.to_string())?;
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(|e| e.to_string())?;
            let name = f.name().unwrap_or_default().trim_end_matches('/').to_string();
            if let Some(rel) = want(&name) { write(&rel, f.is_dir(), &mut f)?; }
        }
    } else if is_tar(arch) {
        let mut t = tar::Archive::new(tar_reader(arch).map_err(|e| e.to_string())?);
        for e in t.entries().map_err(|e| e.to_string())? {
            let mut e = e.map_err(|e| e.to_string())?;
            let name = e.path().map(|p| p.to_string_lossy().trim_start_matches("./").trim_end_matches('/').to_string()).unwrap_or_default();
            let dir = e.header().entry_type().is_dir();
            if let Some(rel) = want(&name) { if dir || e.header().entry_type().is_file() { write(&rel, dir, &mut e)?; } }
        }
    } else if is_7z(arch) {
        let mut failed = None;
        open_7z(arch)?.for_each_entries(|entry, rd| {
            let name = entry.name().replace('\\', "/");
            let result = match want(name.trim_end_matches('/')) {
                Some(rel) => write(&rel, entry.is_directory(), rd),
                // the data of a solid block has to be read past even when it is not wanted
                None => io::copy(rd, &mut io::sink()).map(|_| ()).map_err(|e| e.to_string()),
            };
            if let Err(e) = result { failed = Some(e); return Ok(false); }
            Ok(true)
        }).map_err(|e| format!("extraction failed: {e}"))?;
        if let Some(e) = failed { return Err(e); }
    } else {
        let tmp = dest.join(".ri-extract-tmp");
        let mut c = Command::new("7z");
        c.args(["x", "-y"]).arg(format!("-o{}", tmp.display())).arg(arch);
        for i in inners { c.arg(i); }
        let st = c.output().map_err(|_| "7z is needed to extract this archive".to_string())?;
        if !st.status.success() { let _ = fs::remove_dir_all(&tmp); return Err("extraction failed".into()); }
        if inners.is_empty() {
            for e in fs::read_dir(&tmp).map_err(|e| e.to_string())?.flatten() {
                let t = crate::fsx::unique_name(dest, &e.file_name().to_string_lossy());
                fs::rename(e.path(), t).map_err(|e| e.to_string())?;
            }
        } else {
            for i in inners {
                let src = tmp.join(i);
                let base = Path::new(i).file_name().map(|b| b.to_string_lossy().into_owned()).unwrap_or_default();
                if src.exists() { fs::rename(&src, crate::fsx::unique_name(dest, &base)).map_err(|e| e.to_string())?; }
            }
        }
        let _ = fs::remove_dir_all(&tmp);
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format { Zip, TarGz, SevenZ }
impl Format {
    pub fn ext(self) -> &'static str { match self { Format::Zip => "zip", Format::TarGz => "tar.gz", Format::SevenZ => "7z" } }
}

pub fn compress(paths: &[PathBuf], out: &Path, fmt: Format) -> Result<(), String> {
    match fmt {
        Format::Zip => {
            let f = File::create(out).map_err(|e| e.to_string())?;
            let mut z = zip::ZipWriter::new(f);
            let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            for p in paths {
                let base = p.parent().unwrap_or(Path::new("/"));
                walk(p, &mut vec![], &mut |p, dir| {
                    let rel = p.strip_prefix(base).unwrap_or(p).to_string_lossy().into_owned();
                    if dir { return z.add_directory(format!("{rel}/"), opt).map_err(|e| e.to_string()); }
                    z.start_file(rel, opt).map_err(|e| e.to_string())?;
                    io::copy(&mut File::open(p).map_err(|e| format!("{}: {e}", p.display()))?, &mut z).map(|_| ()).map_err(|e| e.to_string())
                })?;
            }
            z.finish().map_err(|e| e.to_string())?;
        }
        Format::TarGz => {
            let f = File::create(out).map_err(|e| e.to_string())?;
            let mut t = tar::Builder::new(flate2::write::GzEncoder::new(f, flate2::Compression::default()));
            for p in paths {
                let base = p.parent().ok_or("bad path")?;
                walk(p, &mut vec![], &mut |p, dir| {
                    let rel = p.strip_prefix(base).unwrap_or(p);
                    if dir { t.append_dir(rel, p) } else { t.append_path_with_name(p, rel) }.map_err(|e| format!("{}: {e}", p.display()))
                })?;
            }
            t.into_inner().and_then(|g| g.finish()).map_err(|e| e.to_string())?;
        }
        Format::SevenZ => {
            let mut z = sevenz_rust2::ArchiveWriter::create(out).map_err(|e| e.to_string())?;
            for p in paths {
                let base = p.parent().ok_or("bad path")?;
                walk(p, &mut vec![], &mut |p, dir| {
                    let rel = p.strip_prefix(base).unwrap_or(p).to_string_lossy().replace('\\', "/");
                    let entry = sevenz_rust2::ArchiveEntry::from_path(p, rel);
                    let data = if dir { None } else { Some(File::open(p).map_err(|e| format!("{}: {e}", p.display()))?) };
                    z.push_archive_entry(entry, data).map(|_| ()).map_err(|e| format!("{}: {e}", p.display()))
                })?;
            }
            z.finish().map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// Calls `add(path, is_dir)` for `p` and everything below it. Links are followed, except one that leads back to a folder
/// we are already inside (`open`), which would never end. Dead links, sockets and pipes have no contents to store.
fn walk(p: &Path, open: &mut Vec<PathBuf>, add: &mut dyn FnMut(&Path, bool) -> Result<(), String>) -> Result<(), String> {
    let Ok(m) = fs::metadata(p) else { return Ok(()) };
    if m.is_file() { return add(p, false); }
    if !m.is_dir() { return Ok(()); }
    let real = fs::canonicalize(p).map_err(|e| e.to_string())?;
    if open.contains(&real) { return Ok(()); }
    add(p, true)?;
    open.push(real);
    for e in fs::read_dir(p).map_err(|e| format!("{}: {e}", p.display()))?.flatten() { walk(&e.path(), open, add)?; }
    open.pop();
    Ok(())
}
