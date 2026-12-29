// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Thumbnail workers: images, video (ffmpeg) and PDFs (pdftoppm), cached on disk. Newest requests run first.
use std::{
    collections::{HashSet, VecDeque},
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        mpsc::{channel, Receiver},
        Arc, Condvar, Mutex,
    },
};

pub const SIZE: u32 = 192;

pub struct ThumbData { pub path: PathBuf, pub w: usize, pub h: usize, pub rgba: Vec<u8> }

type Queue = Arc<(Mutex<VecDeque<PathBuf>>, Condvar)>;

pub struct Thumbs {
    queue: Queue,
    rx: Receiver<ThumbData>,
    tx: std::sync::mpsc::Sender<ThumbData>,
    notify: crate::jobs::Notify,
    started: bool,
    pending: HashSet<PathBuf>,
    pub failed: HashSet<PathBuf>,
}

fn cache_path(p: &Path, mtime: u64, size: u64) -> Option<PathBuf> {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (p, mtime, size).hash(&mut h);
    Some(dirs::cache_dir()?.join("ri-files").join("thumbs").join(format!("{:016x}.png", h.finish())))
}

pub fn wants_thumb(ext: &str) -> bool {
    matches!(ext, "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v" | "pdf")
}

fn generate(p: &Path) -> Option<(usize, usize, Vec<u8>)> {
    let md = std::fs::metadata(p).ok()?;
    let mt = md.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let cache = cache_path(p, mt, md.len());
    if let Some(c) = &cache {
        if let Ok(img) = image::open(c) { let i = img.to_rgba8(); return Some((i.width() as usize, i.height() as usize, i.into_raw())); }
    }
    let ext = p.extension()?.to_string_lossy().to_lowercase();
    let img = match ext.as_str() {
        "mp4" | "mkv" | "webm" | "avi" | "mov" | "m4v" => {
            let o = Command::new("ffmpeg").args(["-v", "quiet", "-ss", "2", "-i"]).arg(p).args(["-frames:v", "1", "-vf", &format!("scale={SIZE}:-1"), "-f", "image2pipe", "-vcodec", "png", "-"]).stdin(Stdio::null()).output().ok()?;
            let o = if o.stdout.is_empty() {
                Command::new("ffmpeg").args(["-v", "quiet", "-i"]).arg(p).args(["-frames:v", "1", "-vf", &format!("scale={SIZE}:-1"), "-f", "image2pipe", "-vcodec", "png", "-"]).stdin(Stdio::null()).output().ok()?
            } else { o };
            image::load_from_memory(&o.stdout).ok()?
        }
        "pdf" => {
            let o = Command::new("pdftoppm").args(["-f", "1", "-l", "1", "-scale-to", &SIZE.to_string(), "-png"]).arg(p).stdin(Stdio::null()).output().ok()?;
            image::load_from_memory(&o.stdout).ok()?
        }
        _ => {
            if md.len() > 80 * 1024 * 1024 { return None; }
            image::open(p).ok()?
        }
    };
    let t = img.thumbnail(SIZE, SIZE).to_rgba8();
    if let Some(c) = &cache {
        if let Some(d) = c.parent() { let _ = std::fs::create_dir_all(d); }
        let _ = t.save_with_format(c, image::ImageFormat::Png);
    }
    Some((t.width() as usize, t.height() as usize, t.into_raw()))
}

impl Thumbs {
    pub fn new(notify: crate::jobs::Notify) -> Thumbs {
        let queue: Queue = Arc::new((Mutex::new(VecDeque::new()), Condvar::new()));
        let (tx, rx) = channel();
        Thumbs { queue, rx, tx, notify, started: false, pending: HashSet::new(), failed: HashSet::new() }
    }

    /// Worker threads start on the first thumbnail request, so folders without images cost nothing.
    fn start(&mut self) {
        self.started = true;
        let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2).clamp(2, 4) - 1;
        for _ in 0..n.max(1) {
            let (q, tx, notify) = (self.queue.clone(), self.tx.clone(), self.notify.clone());
            std::thread::spawn(move || loop {
                let p = {
                    let (m, cv) = &*q;
                    let mut g = m.lock().unwrap();
                    loop { if let Some(p) = g.pop_back() { break p; } g = cv.wait(g).unwrap(); }
                };
                let (w, h, rgba) = generate(&p).unwrap_or((0, 0, vec![]));
                let _ = tx.send(ThumbData { path: p, w, h, rgba });
                notify();
            });
        }
    }

    pub fn request(&mut self, p: &Path) {
        if self.failed.contains(p) || !self.pending.insert(p.to_path_buf()) { return; }
        if !self.started { self.start(); }
        let (m, cv) = &*self.queue;
        m.lock().unwrap().push_back(p.to_path_buf());
        cv.notify_one();
    }

    /// Forget requests that were never started (called when navigating away).
    pub fn clear_queue(&mut self) {
        let (m, _) = &*self.queue;
        let mut g = m.lock().unwrap();
        for p in g.drain(..) { self.pending.remove(&p); }
    }

    pub fn poll(&mut self) -> Vec<ThumbData> {
        let mut v = vec![];
        while let Ok(d) = self.rx.try_recv() {
            self.pending.remove(&d.path);
            if d.w == 0 { self.failed.insert(d.path.clone()); }
            v.push(d);
        }
        v
    }
}
