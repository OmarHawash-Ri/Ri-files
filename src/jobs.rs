// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Background file operations with progress, pause, cancel and an undo-friendly result list.
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Conflict { Rename, Overwrite, Skip }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Copy, Move, Delete, Trash, Extract, Compress, Convert }

pub struct Job {
    pub title: String,
    pub kind: Kind,
    pub total: AtomicU64,
    pub done: AtomicU64,
    pub cancel: AtomicBool,
    pub pause: AtomicBool,
    pub finished: AtomicBool,
    pub error: Mutex<Option<String>>,
    pub current: Mutex<String>,
    /// (from, to) pairs of finished top-level items, used for undo.
    pub results: Mutex<Vec<(PathBuf, PathBuf)>>,
    pub started: Instant,
    pub limit_bps: AtomicU64,
    pub verify: AtomicBool,
    pub dest_dir: Mutex<Option<PathBuf>>,
    /// Something was merged into a folder that already existed, which undo cannot take apart again.
    pub merged: AtomicBool,
}

pub type Notify = Arc<dyn Fn() + Send + Sync>;

impl Job {
    pub fn new(title: impl Into<String>, kind: Kind) -> Arc<Job> {
        Arc::new(Job {
            title: title.into(),
            kind,
            total: AtomicU64::new(0),
            done: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
            pause: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            error: Mutex::new(None),
            current: Mutex::new(String::new()),
            results: Mutex::new(vec![]),
            started: Instant::now(),
            limit_bps: AtomicU64::new(0),
            verify: AtomicBool::new(false),
            dest_dir: Mutex::new(None),
            merged: AtomicBool::new(false),
        })
    }
    pub fn fraction(&self) -> f32 {
        let t = self.total.load(Relaxed);
        if t == 0 { if self.finished.load(Relaxed) { 1.0 } else { 0.0 } } else { (self.done.load(Relaxed) as f64 / t as f64).min(1.0) as f32 }
    }
    pub fn speed(&self) -> f64 {
        self.done.load(Relaxed) as f64 / self.started.elapsed().as_secs_f64().max(0.001)
    }
    pub fn is_cancelled(&self) -> bool { self.cancel.load(Relaxed) }
    fn set_current(&self, p: &Path) { if let Ok(mut c) = self.current.lock() { *c = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(); } }
    fn push_result(&self, from: &Path, to: &Path) { if let Ok(mut r) = self.results.lock() { r.push((from.to_path_buf(), to.to_path_buf())); } }
    fn gate(&self) -> Result<(), String> {
        while self.pause.load(Relaxed) && !self.cancel.load(Relaxed) { std::thread::sleep(Duration::from_millis(80)); }
        if self.cancel.load(Relaxed) { Err("cancelled".into()) } else { Ok(()) }
    }
    fn throttle(&self, bytes: u64, since: Instant) {
        let lim = self.limit_bps.load(Relaxed);
        if lim == 0 { return; }
        let want = Duration::from_secs_f64(bytes as f64 / lim as f64);
        if let Some(rest) = want.checked_sub(since.elapsed()) { std::thread::sleep(rest); }
    }
}

pub fn run<F>(job: Arc<Job>, notify: Notify, f: F)
where
    F: FnOnce(&Job) -> Result<(), String> + Send + 'static,
{
    std::thread::spawn(move || {
        let r = f(&job);
        if let Err(e) = r { if e != "cancelled" { *job.error.lock().unwrap() = Some(e); } }
        job.finished.store(true, Relaxed);
        notify();
    });
}

// ---------------- scanning ----------------
fn tree_size(p: &Path) -> u64 {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => fs::read_dir(p).map(|rd| rd.flatten().map(|e| tree_size(&e.path())).sum()).unwrap_or(0),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

/// Names from `sources` that already exist in `dest`.
pub fn conflicts(sources: &[PathBuf], dest: &Path) -> Vec<String> {
    sources.iter().filter_map(|s| s.file_name()).filter(|n| fs::symlink_metadata(dest.join(n)).is_ok()).map(|n| n.to_string_lossy().into_owned()).collect()
}

// ---------------- copy engine ----------------
fn copy_file(job: &Job, src: &Path, dst: &Path) -> Result<(), String> {
    let meta = fs::metadata(src).map_err(|e| format!("{}: {e}", src.display()))?;
    let len = meta.len();
    if len < 4 * 1024 * 1024 && job.limit_bps.load(Relaxed) == 0 {
        fs::copy(src, dst).map_err(|e| format!("{}: {e}", src.display()))?;
        job.done.fetch_add(len, Relaxed);
    } else {
        let mut fin = File::open(src).map_err(|e| format!("{}: {e}", src.display()))?;
        let mut fout = File::create(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
        let mut left = len;
        let mut kernel_ok = true;
        let mut buf: Vec<u8> = Vec::new();
        while left > 0 {
            job.gate().map_err(|e| { let _ = fs::remove_file(dst); e })?;
            let t = Instant::now();
            let chunk = left.min(4 * 1024 * 1024) as usize;
            let mut n: isize = -1;
            if kernel_ok {
                n = kernel_copy(&fin, &fout, chunk);
                if n < 0 { kernel_ok = false; }
            }
            if n < 0 {
                buf.resize(chunk, 0);
                let r = fin.read(&mut buf).map_err(|e| e.to_string())?;
                if r == 0 { break; }
                fout.write_all(&buf[..r]).map_err(|e| e.to_string())?;
                n = r as isize;
            }
            if n == 0 { break; }
            left -= n as u64;
            job.done.fetch_add(n as u64, Relaxed);
            job.throttle(n as u64, t);
        }
        let _ = fout.set_modified(meta.modified().unwrap_or(std::time::SystemTime::now()));
    }
    let _ = fs::set_permissions(dst, meta.permissions());
    if job.verify.load(Relaxed) && !same_bytes(src, dst) {
        return Err(format!("verification failed: {}", dst.display()));
    }
    Ok(())
}

/// In-kernel copy of up to `chunk` bytes (Linux `copy_file_range`); -1 when unavailable, so the caller falls back to read/write.
#[cfg(target_os = "linux")]
fn kernel_copy(fin: &File, fout: &File, chunk: usize) -> isize {
    use std::os::unix::io::AsRawFd;
    unsafe { libc::copy_file_range(fin.as_raw_fd(), std::ptr::null_mut(), fout.as_raw_fd(), std::ptr::null_mut(), chunk, 0) }
}
#[cfg(not(target_os = "linux"))]
fn kernel_copy(_fin: &File, _fout: &File, _chunk: usize) -> isize { -1 }

#[cfg(unix)]
fn make_symlink(target: &Path, dst: &Path, _src: &Path) -> std::io::Result<()> { std::os::unix::fs::symlink(target, dst) }
/// Windows needs to know whether the link points at a folder; creating one needs Developer Mode or elevation, otherwise this errors.
#[cfg(windows)]
fn make_symlink(target: &Path, dst: &Path, src: &Path) -> std::io::Result<()> {
    let base = src.parent().unwrap_or(Path::new("."));
    if base.join(target).is_dir() { std::os::windows::fs::symlink_dir(target, dst) } else { std::os::windows::fs::symlink_file(target, dst) }
}

fn same_bytes(a: &Path, b: &Path) -> bool {
    let (Ok(mut fa), Ok(mut fb)) = (File::open(a), File::open(b)) else { return false };
    let (mut ba, mut bb) = (vec![0u8; 1 << 20], vec![0u8; 1 << 20]);
    loop {
        let (Ok(na), Ok(nb)) = (fa.read(&mut ba), fb.read(&mut bb)) else { return false };
        if na != nb || ba[..na] != bb[..nb] { return false; }
        if na == 0 { return true; }
    }
}

fn copy_tree(job: &Job, src: &Path, dst: &Path, policy: Conflict) -> Result<(), String> {
    job.gate()?;
    job.set_current(src);
    let lm = fs::symlink_metadata(src).map_err(|e| format!("{}: {e}", src.display()))?;
    if lm.file_type().is_symlink() {
        let t = fs::read_link(src).map_err(|e| e.to_string())?;
        let _ = fs::remove_file(dst);
        make_symlink(&t, dst, src).map_err(|e| e.to_string())?;
    } else if lm.is_dir() {
        fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
        for e in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
            let t = dst.join(e.file_name());
            if fs::symlink_metadata(&t).is_ok() {
                match policy {
                    Conflict::Skip => { job.done.fetch_add(tree_size(&e.path()), Relaxed); continue; }
                    Conflict::Rename => {
                        let n = crate::fsx::unique_name(dst, &e.file_name().to_string_lossy());
                        copy_tree(job, &e.path(), &n, policy)?;
                        continue;
                    }
                    Conflict::Overwrite => {}
                }
            }
            copy_tree(job, &e.path(), &t, policy)?;
        }
        let _ = fs::set_permissions(dst, lm.permissions());
    } else {
        if policy == Conflict::Overwrite { let _ = fs::remove_file(dst); }
        copy_file(job, src, dst)?;
    }
    Ok(())
}

fn remove_any(p: &Path) -> std::io::Result<()> {
    match fs::symlink_metadata(p) { Ok(m) if m.is_dir() => fs::remove_dir_all(p), Ok(_) => fs::remove_file(p), Err(e) => Err(e) }
}

/// A folder itself, not a link to one.
fn is_real_dir(p: &Path) -> bool { fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) }

/// `p` with the links in its parent folders resolved, so two routes to one place compare equal.
fn real(p: &Path) -> PathBuf {
    match (p.parent().and_then(|d| fs::canonicalize(d).ok()), p.file_name()) {
        (Some(d), Some(n)) => d.join(n),
        _ => p.to_path_buf(),
    }
}

/// Moves `from` to exactly `to`, which must be free.
pub fn move_exact(from: &Path, to: &Path) -> Result<(), String> {
    if fs::symlink_metadata(to).is_ok() && real(from) != real(to) { return Err(format!("{} already exists", to.display())); }
    if fs::rename(from, to).is_ok() { return Ok(()); }
    copy_tree(&Job::new("move", Kind::Move), from, to, Conflict::Overwrite)?;
    remove_any(from).map_err(|e| e.to_string())
}

pub fn copy_move(job: &Job, sources: &[PathBuf], dest: &Path, mv: bool, policy: Conflict) -> Result<(), String> {
    *job.dest_dir.lock().unwrap() = Some(dest.to_path_buf());
    job.total.store(sources.iter().map(|s| if crate::archive::split(s).is_some() { 0 } else { tree_size(s) }).sum(), Relaxed);
    fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    for src in sources {
        job.gate()?;
        // archive members: extract
        if let Some((arch, inner)) = crate::archive::split(src) {
            job.set_current(src);
            let made = crate::archive::extract(&arch, &[inner], dest)?;
            for m in made { job.push_result(src, &m); }
            continue;
        }
        let Some(name) = src.file_name() else { continue };
        let mut target = dest.join(name);
        let same_dir = src.parent() == Some(dest);
        let is_dir = is_real_dir(src);
        if is_dir && fs::canonicalize(dest).map_err(|e| e.to_string())?.starts_with(real(src)) { return Err("cannot copy a folder into itself".into()); }
        let mut merge = false;
        if fs::symlink_metadata(&target).is_ok() {
            // the target may be the source itself, reached through a link
            let same = real(src) == real(&target);
            if mv && (same_dir || same) { continue; }
            match policy {
                Conflict::Skip => { job.done.fetch_add(tree_size(src), Relaxed); continue; }
                Conflict::Rename => target = crate::fsx::unique_name(dest, &name.to_string_lossy()),
                Conflict::Overwrite => {
                    if same { continue; }
                    if real(src).starts_with(real(&target)) { return Err(format!("cannot replace {} with something inside it", target.display())); }
                    if is_dir && is_real_dir(&target) { merge = true; } else { remove_any(&target).map_err(|e| e.to_string())?; }
                }
            }
        }
        job.set_current(src);
        if mv {
            if fs::rename(src, &target).is_ok() {
                job.done.fetch_add(tree_size(&target), Relaxed);
            } else {
                copy_tree(job, src, &target, policy)?;
                remove_any(src).map_err(|e| e.to_string())?;
            }
        } else {
            copy_tree(job, src, &target, policy)?;
        }
        if merge { job.merged.store(true, Relaxed); } else { job.push_result(src, &target); }
    }
    Ok(())
}

pub fn delete_forever(job: &Job, paths: &[PathBuf]) -> Result<(), String> {
    job.total.store(paths.len() as u64, Relaxed);
    for p in paths {
        job.gate()?;
        job.set_current(p);
        remove_any(p).map_err(|e| format!("{}: {e}", p.display()))?;
        job.done.fetch_add(1, Relaxed);
    }
    Ok(())
}

pub fn trash_paths(job: &Job, paths: &[PathBuf]) -> Result<(), String> {
    job.total.store(paths.len() as u64, Relaxed);
    for chunk in paths.chunks(1000) {
        job.gate()?;
        crate::trash::trash(chunk)?;
        for p in chunk { job.push_result(p, p); }
        job.done.fetch_add(chunk.len() as u64, Relaxed);
    }
    Ok(())
}

pub fn extract_job(job: &Job, archives: &[PathBuf], dest_for: impl Fn(&Path) -> PathBuf) -> Result<(), String> {
    job.total.store(archives.len() as u64, Relaxed);
    for a in archives {
        job.gate()?;
        job.set_current(a);
        let dest = dest_for(a);
        let made = crate::archive::extract(a, &[], &dest)?;
        for m in made { job.push_result(a, &m); }
        job.done.fetch_add(1, Relaxed);
    }
    Ok(())
}

pub fn compress_job(job: &Job, paths: &[PathBuf], out: &Path, fmt: crate::archive::Format) -> Result<(), String> {
    job.total.store(0, Relaxed);
    job.set_current(out);
    crate::archive::compress(paths, out, fmt)?;
    job.push_result(&paths[0], out);
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImgFmt { Png, Jpeg, Webp, Bmp, Gif }
impl ImgFmt { pub fn ext(self) -> &'static str { match self { ImgFmt::Png => "png", ImgFmt::Jpeg => "jpg", ImgFmt::Webp => "webp", ImgFmt::Bmp => "bmp", ImgFmt::Gif => "gif" } } }

pub fn convert_job(job: &Job, paths: &[PathBuf], fmt: ImgFmt, quality: u8, max_dim: u32) -> Result<(), String> {
    job.total.store(paths.len() as u64, Relaxed);
    for p in paths {
        job.gate()?;
        job.set_current(p);
        let mut img = image::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
        if max_dim > 0 && (img.width() > max_dim || img.height() > max_dim) { img = img.resize(max_dim, max_dim, image::imageops::FilterType::Lanczos3); }
        let out = crate::fsx::unique_name(p.parent().unwrap_or(Path::new(".")), &format!("{}.{}", p.file_stem().unwrap_or_default().to_string_lossy(), fmt.ext()));
        match fmt {
            ImgFmt::Jpeg => {
                let f = File::create(&out).map_err(|e| e.to_string())?;
                let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(f), quality.clamp(1, 100));
                img.to_rgb8().write_with_encoder(enc).map_err(|e| e.to_string())?;
            }
            ImgFmt::Png => img.save_with_format(&out, image::ImageFormat::Png).map_err(|e| e.to_string())?,
            ImgFmt::Webp => img.save_with_format(&out, image::ImageFormat::WebP).map_err(|e| e.to_string())?,
            ImgFmt::Bmp => img.save_with_format(&out, image::ImageFormat::Bmp).map_err(|e| e.to_string())?,
            ImgFmt::Gif => img.save_with_format(&out, image::ImageFormat::Gif).map_err(|e| e.to_string())?,
        }
        job.push_result(p, &out);
        job.done.fetch_add(1, Relaxed);
    }
    Ok(())
}

/// Renames many files safely (two-phase through temp names so swaps and chains work).
/// All or nothing: if any one fails, every item goes back to its old name.
pub fn rename_many(pairs: &[(PathBuf, PathBuf)]) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    // a name with a slash or ".." in it would move the item somewhere else
    if pairs.iter().any(|(from, to)| to.file_name().is_none() || to.parent() != from.parent()) { return Err("Invalid name".into()); }
    let mut staged: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::new();
    let unstage = |staged: &[(PathBuf, PathBuf, PathBuf)]| for (from, tmp, _) in staged { let _ = fs::rename(tmp, from); };
    for (i, (from, to)) in pairs.iter().enumerate() {
        if from == to { continue; }
        let tmp = from.with_file_name(format!(".ri-rename-{}-{i}", std::process::id()));
        if let Err(e) = fs::rename(from, &tmp) { unstage(&staged); return Err(format!("{}: {e}", from.display())); }
        staged.push((from.clone(), tmp, to.clone()));
    }
    for (n, (_, tmp, to)) in staged.iter().enumerate() {
        let failed = if fs::symlink_metadata(to).is_ok() { Some(format!("{} already exists", to.display())) } else { fs::rename(tmp, to).err().map(|e| e.to_string()) };
        if let Some(e) = failed {
            for (_, tmp, to) in &staged[..n] { let _ = fs::rename(to, tmp); }
            unstage(&staged);
            return Err(e);
        }
    }
    Ok(staged.into_iter().map(|(from, _, to)| (from, to)).collect())
}
