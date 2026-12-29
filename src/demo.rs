// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Demo recorder (dev aid): `RI_DEMO=/out ri-files /scratch/root` plays a scripted tour of real operations and records the
//! app's own window to `/out/demo.mp4` (30 fps, wall-clock timed, so slow moments stay slow). Timings, memory samples and
//! the scene marks go to `/out/timings.tsv`; a PNG of each scene's last frame goes to `/out/shots/`.
//!
//! The start folder must contain `100K files/` (the files to list and delete); its parent may hold `usb.img` (a disk image that is
//! attached with `udisksctl loop-setup` to stand in for a plugged-in USB stick). Everything in `100K files/` is deleted.
use crate::{app::App, dialogs::Dialog, model::*};
use eframe::egui::{self, Context};
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{atomic::Ordering::Relaxed, mpsc, Arc},
    time::{Duration, Instant},
};

type Act = fn(&mut App, &Path);
type Until = fn(&App, &Path) -> bool;

/// (scene, action, wait until, then hold seconds, save a PNG)
const STEPS: &[(&str, Act, Until, f32, bool)] = &[
    ("home", |a, _| {
        a.cfg.theme = "dark".into(); a.cfg.bg_mix = "aurora".into(); a.cfg.glass = true; a.cfg.preview_pane = false; a.theme_dirty = true;
    }, loaded, 1.2, true),
    ("folder-tree", |a, r| {
        let n = a.notify.clone();
        a.tree.expand(r.to_path_buf(), false, &n);
        a.tree.expand(r.join("Documents"), false, &n);
        a.tree.expand(r.join("Projects"), false, &n);
    }, always, 1.3, true),
    ("open-100k", |a, r| a.exec(Cmd::Go(r.join("100K files"))), |a, _| { let t = a.panes[a.focus].tab(); !t.loading && t.entries.len() >= 100_000 }, 1.8, true),
    ("select-100k", |a, _| a.exec(Cmd::SelectAll), always, 1.0, true),
    ("confirm-delete", |a, _| { let s = a.tab().selection(); a.exec(Cmd::DeleteForever(s)); }, |a, _| a.dialog.is_some(), 1.4, true),
    ("delete-100k", |a, _| { if let Some(Dialog::Confirm { act, .. }) = a.dialog.take() { a.confirmed(act); } },
        |a, r| !a.jobs.is_empty() && a.jobs.iter().all(|(j, _)| j.finished.load(Relaxed)) && std::fs::read_dir(r.join("100K files")).is_ok_and(|mut d| d.next().is_none()), 1.8, true),
    ("documents", |a, r| a.exec(Cmd::Go(r.join("Documents"))), loaded, 0.8, false),
    ("open-file", |a, _| {
        let t = a.tab();
        if let Some(vi) = t.view.iter().position(|&k| t.entries[k].name.ends_with(".pptx")) { t.select_only(vi); }
        a.exec(Cmd::QuickLook);
    }, |a, _| a.ql.as_ref().is_some_and(|q| q.doc.is_some()), 2.2, true),
    ("usb-plug", |a, r| {
        a.ql = None;
        a.exec(Cmd::Go(r.to_path_buf()));
        // a disk image attached as a loop device stands in for a plugged-in stick; Ri Files mounts it by itself
        let img = r.parent().unwrap_or(r).join("usb.img");
        std::thread::spawn(move || { let _ = Command::new("udisksctl").args(["loop-setup", "--no-user-interaction", "-f"]).arg(img).status(); });
    }, |a, _| a.drives.iter().any(|d| d.dev.starts_with("/dev/loop") && d.mount.is_some()), 2.0, true),
    ("usb-open", |a, _| {
        if let Some(m) = a.drives.iter().find(|d| d.dev.starts_with("/dev/loop")).and_then(|d| d.mount.clone()) { a.exec(Cmd::Go(m)); }
    }, loaded, 1.8, true),
    ("usb-eject", |a, r| {
        a.exec(Cmd::Go(r.to_path_buf()));
        if let Some(dev) = a.drives.iter().find(|d| d.dev.starts_with("/dev/loop")).map(|d| d.dev.clone()) { a.exec(Cmd::Eject(dev)); }
    }, |a, _| !a.drives.iter().any(|d| d.dev.starts_with("/dev/loop") && d.mount.is_some()), 1.8, true),
    ("hero-glass-details", |a, r| {
        a.cfg.theme = "dark".into(); a.cfg.bg_mix = "aurora".into(); a.cfg.glass = true;
        a.theme_dirty = true;
        a.exec(Cmd::SetFolderColor(vec![r.join("Documents")], Some("purple".into())));
        a.exec(Cmd::SetFolderColor(vec![r.join("Photos")], Some("blue".into())));
        a.exec(Cmd::SetFolderColor(vec![r.join("Projects")], Some("green".into())));
        a.exec(Cmd::SetFolderColor(vec![r.join("Music")], Some("orange".into())));
        a.exec(Cmd::SetFolderEmblem(vec![r.join("Projects")], Some("code".into())));
        a.exec(Cmd::SetFolderEmblem(vec![r.join("Photos")], Some("photo".into())));
        a.exec(Cmd::SetFolderEmblem(vec![r.join("Music")], Some("music".into())));
        a.exec(Cmd::SetFolderEmblem(vec![r.join("Documents")], Some("star".into())));
    }, |a, _| !a.panes[a.focus].tab().loading, 1.2, true),
    ("rtl-multilingual", |a, r| {
        a.cfg.bg_mix = "ri".into(); a.theme_dirty = true;
        a.exec(Cmd::Go(r.join("Languages")));
        a.exec(Cmd::SetView(ViewMode::Details));
    }, |a, _| !a.panes[a.focus].tab().loading, 0.9, true),
    ("rtl-rename", |a, r| {
        a.exec(Cmd::Rename(r.join("Languages/مرحبا بالعالم.docx")));
    }, always, 0.7, true),
    ("multipane-drawer", |a, r| {
        a.rename = None;
        a.cfg.bg_mix = "aurora".into(); a.theme_dirty = true;
        a.exec(Cmd::Go(r.to_path_buf()));
        a.exec(Cmd::SetPaneLayout("three".into()));
        let n = a.notify.clone();
        let c = &a.cfg;
        a.panes[1].tab_mut().path = r.join("Photos"); a.panes[1].tab_mut().reload(&n, c);
        a.panes[2].tab_mut().path = r.join("Documents"); a.panes[2].tab_mut().reload(&n, c);
        a.drawer.add(vec![r.join("README.md"), r.join("Manual.pdf"), r.join("Documents/Launch plan.md")]);
    }, |a, _| !a.panes[1].tab().loading && !a.panes[2].tab().loading, 1.2, true),
    ("photos-timeline", |a, r| {
        a.drawer.open = false;
        a.exec(Cmd::SetPaneLayout("single".into()));
        a.cfg.bg_mix = "ocean".into(); a.theme_dirty = true;
        a.exec(Cmd::Go(r.join("Photos")));
        a.exec(Cmd::SetView(ViewMode::Photos));
    }, |a, _| !a.panes[0].tab().loading, 2.4, true),
    ("light-glass-preview", |a, r| {
        a.cfg.theme = "light".into(); a.cfg.bg_mix = "ocean".into(); a.cfg.glass = true; a.theme_dirty = true;
        a.exec(Cmd::Go(r.join("Documents")));
        a.exec(Cmd::SetView(ViewMode::Grid));
        a.cfg.preview_pane = true;
        let t = a.tab();
        if let Some(vi) = t.view.iter().position(|&k| t.entries[k].name == "Launch plan.md") { t.select_only(vi); }
    }, |a, _| !a.panes[0].tab().loading, 0.9, true),
    ("free-up-space", |a, _| {
        a.cfg.theme = "dark".into(); a.cfg.bg_mix = "grape".into(); a.cfg.preview_pane = false; a.theme_dirty = true;
        a.exec(Cmd::SetView(ViewMode::Details));
        a.exec(Cmd::FreeUpSpace);
    }, always, 0.9, true),
    ("search-category", |a, _| {
        a.cfg.bg_mix = "ocean".into(); a.theme_dirty = true;
        a.dialog = Some(crate::dialogs::Dialog::Search { text: String::new(), content: false, regex: false, category: "images".into(), recursive: true });
    }, always, 0.8, true),
    ("theme-settings", |a, _| {
        a.cfg.theme = "gray".into(); a.cfg.bg_mix = "aurora".into(); a.theme_dirty = true;
        a.exec(Cmd::Settings);
    }, always, 0.8, true),
    ("context-menu-emblems", |a, _r| {
        a.cfg.theme = "dark".into(); a.cfg.bg_mix = "aurora".into(); a.cfg.glass = true; a.theme_dirty = true;
        a.cfg.preview_pane = false; a.dialog = None;
        a.tab().select_only(2);
        a.debug_menu = 1;
    }, |a, _| !a.panes[a.focus].tab().loading, 0.9, true),
    ("command-palette", |a, _| {
        a.debug_menu = 0;
        a.dialog = Some(crate::dialogs::Dialog::Palette { query: "layout".into(), sel: 0 });
    }, always, 0.8, true),
    ("properties-format", |a, r| {
        a.dialog = None;
        a.exec(Cmd::Properties(vec![r.join("Photos/Cyber_01.jpg")]));
    }, always, 1.0, true),
    ("4panes-grid", |a, r| {
        a.dialog = None;
        a.exec(Cmd::SetPaneLayout("four".into()));
        let n = a.notify.clone();
        let c = &a.cfg;
        a.panes[1].tab_mut().path = r.join("Photos"); a.panes[1].tab_mut().mode = ViewMode::Grid; a.panes[1].tab_mut().reload(&n, c);
        a.panes[2].tab_mut().path = r.join("Documents"); a.panes[2].tab_mut().reload(&n, c);
        a.panes[3].tab_mut().path = r.join("Languages"); a.panes[3].tab_mut().reload(&n, c);
    }, |a, _| !a.panes[1].tab().loading && !a.panes[2].tab().loading && !a.panes[3].tab().loading, 1.4, true),
];
fn loaded(a: &App, _: &Path) -> bool { !a.panes[a.focus].tab().loading }
const BENCH_STEPS: &[(&str, Act, Until, f32, bool)] = &[
    ("prep_copy", |a, r| a.exec(Cmd::Go(r.join("copy_src"))), |a, _| listed(a, 20_034), 3.0, false),
    ("bench_copy_20034", |a, r| { a.exec(Cmd::SelectAll); let s = a.tab().selection(); a.run_transfer(s, r.join("copy_dst"), false, crate::jobs::Conflict::Rename); }, jobs_done, 3.0, false),
    ("prep_move", |a, r| a.exec(Cmd::Go(r.join("move_src"))), |a, _| listed(a, 20_000), 3.0, false),
    ("bench_move_20000", |a, r| { a.exec(Cmd::SelectAll); let s = a.tab().selection(); a.run_transfer(s, r.join("move_dst"), true, crate::jobs::Conflict::Rename); }, jobs_done, 3.0, false),
    ("bench_open_100k_names", |a, r| a.exec(Cmd::Go(r.join("big"))), |a, _| a.panes[a.focus].tab().entries.len() >= 100_000, 0.0, false),
    ("bench_open_100k_full", |_, _| {}, |a, _| listed(a, 100_000), 3.0, false),
    ("prep_del20k", |a, r| a.exec(Cmd::Go(r.join("del20k"))), |a, _| listed(a, 20_000), 1.0, false),
    ("select_del20k", |a, _| a.exec(Cmd::SelectAll), always, 2.0, false),
    ("bench_delete_20000", |a, _| { let s = a.tab().selection(); a.confirmed(crate::dialogs::ConfirmAct::Delete(s)); }, jobs_done, 3.0, false),
    ("prep_del100k", |a, r| a.exec(Cmd::Go(r.join("big"))), |a, _| listed(a, 100_000), 1.0, false),
    ("select_del100k", |a, _| a.exec(Cmd::SelectAll), always, 2.0, false),
    ("bench_delete_100000", |a, _| { let s = a.tab().selection(); a.confirmed(crate::dialogs::ConfirmAct::Delete(s)); }, jobs_done, 3.0, false),
    ("prep_find500k", |a, r| a.exec(Cmd::Go(r.join("find500k"))), |a, _| listed(a, 500), 3.0, false),
    ("bench_find_500k", |a, _| a.run_search("needle".into(), false, false), found, 3.0, false),
    ("prep_find1m", |a, r| a.exec(Cmd::Go(r.to_path_buf().join("find1m"))), |a, _| listed(a, 1000), 3.0, false),
    ("bench_find_1m", |a, _| a.run_search("needle".into(), false, false), found, 3.0, false),
    ("prep_trash", |a, r| a.exec(Cmd::Go(r.join("move_dst"))), |a, _| listed(a, 20_000), 1.0, false),
    ("select_trash", |a, _| a.exec(Cmd::SelectAll), always, 2.0, false),
    ("bench_trash_20000", |a, _| { let s = a.tab().selection(); a.confirmed(crate::dialogs::ConfirmAct::Trash(s)); }, |a, r| jobs_done(a, r) || std::fs::read_dir(r.join("move_dst")).is_ok_and(|mut d| d.next().is_none()), 3.0, false),
    ("prep_drive", |a, _| a.exec(Cmd::Go("/".into())), |a, _| listed(a, 5), 2.0, false),
    ("bench_search_drive", |a, _| a.run_search("no-such-name-anywhere".into(), false, false), |a, _| a.panes[a.focus].tab().search.as_ref().is_some_and(|s| !s.running), 3.0, false),
];
fn listed(a: &App, n: usize) -> bool { let t = a.panes[a.focus].tab(); !t.loading && t.entries.len() >= n }
fn jobs_done(a: &App, _: &Path) -> bool { !a.jobs.is_empty() && a.jobs.iter().all(|(j, _)| j.finished.load(Relaxed)) }
fn found(a: &App, _: &Path) -> bool { let t = a.panes[a.focus].tab(); t.search.as_ref().is_some_and(|s| !s.running) && !t.entries.is_empty() }
fn always(_: &App, _: &Path) -> bool { true }

pub struct Demo {
    root: PathBuf,
    out: PathBuf,
    bench_only: bool,
    step: usize,
    acted_at: Option<Instant>,
    met_at: Option<Instant>,
    t0: Option<Instant>,
    tx: Option<mpsc::Sender<(Instant, Arc<egui::ColorImage>)>>,
    writer: Option<std::thread::JoinHandle<()>>,
    log: Vec<String>,
    last_mem: Instant,
    ready_logged: bool,
    shot_pending: Option<&'static str>,
    shot_done: bool,
    /// Tells the writer to finish: screenshot callbacks still queued keep the channel open.
    stop: Arc<std::sync::atomic::AtomicBool>,
}

fn rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())).unwrap_or(0.0) / 1024.0
}

impl Demo {
    pub fn from_env(root: Option<PathBuf>) -> Option<Demo> {
        if let Some(out) = std::env::var_os("RI_BENCH") {
            let out = PathBuf::from(out);
            return Some(Demo { root: root.unwrap_or_default(), out, bench_only: true, step: 0, acted_at: None, met_at: None, t0: None, tx: None, writer: None, log: vec![], last_mem: Instant::now(), ready_logged: false, shot_pending: None, shot_done: false, stop: Arc::new(std::sync::atomic::AtomicBool::new(false)) });
        }
        let out = PathBuf::from(std::env::var_os("RI_DEMO")?);
        let _ = std::fs::create_dir_all(out.join("shots"));
        Some(Demo { root: root.unwrap_or_default(), out, bench_only: false, step: 0, acted_at: None, met_at: None, t0: None, tx: None, writer: None, log: vec![], last_mem: Instant::now(), ready_logged: false, shot_pending: None, shot_done: false, stop: Arc::new(std::sync::atomic::AtomicBool::new(false)) })
    }

    fn rel(&self, t: Instant) -> f64 { self.t0.map(|t0| t.saturating_duration_since(t0).as_secs_f64()).unwrap_or(0.0) }

    fn start_writer(&mut self, w: usize, h: usize, t0: Instant) {
        let path = self.out.join("demo.mp4");
        let (tx, rx) = mpsc::channel::<(Instant, Arc<egui::ColorImage>)>();
        let stop = self.stop.clone();
        let child: Option<Child> = Command::new("ffmpeg")
            .args(["-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{w}x{h}"), "-r", "30", "-i", "-",
                   "-c:v", "libx264", "-preset", "ultrafast", "-crf", "8", "-pix_fmt", "yuv444p"])
            .arg(&path).stdin(Stdio::piped()).spawn().ok();
        self.writer = Some(std::thread::spawn(move || {
            let Some(mut child) = child else { return };
            let mut stdin = child.stdin.take().unwrap();
            let mut written: u64 = 0;
            let mut last: Vec<u8> = vec![];
            loop {
                let (t, img) = match rx.recv_timeout(Duration::from_millis(300)) {
                    Ok(m) => m,
                    Err(mpsc::RecvTimeoutError::Timeout) => { if stop.load(Relaxed) { break; } continue; }
                    Err(_) => break,
                };
                if img.width() != w || img.height() != h { continue; }
                let due = (t.saturating_duration_since(t0).as_secs_f64() * 30.0) as u64;
                if written > due { continue; }
                last = img.pixels().iter().flat_map(|c| c.to_array()).collect();
                while written <= due { if stdin.write_all(&last).is_err() { return; } written += 1; }
            }
            for _ in 0..15 { let _ = stdin.write_all(&last); }
            drop(stdin);
            let _ = child.wait();
        }));
        self.tx = Some(tx);
    }
}

fn pss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/smaps_rollup").ok().and_then(|s| s.lines().find(|l| l.starts_with("Pss:"))?.split_whitespace().nth(1)?.parse::<f64>().ok()).map_or(0.0, |kb| kb / 1024.0)
}

pub fn drive(app: &mut App, ctx: &Context) {
    if app.demo.is_none() { return; }
    // keep the recording free of the recording machine's own disks, cloud accounts and repository
    app.drives.retain(|d| d.removable);
    app.remotes = None;
    // the pointer may be resting over the window: no hover previews on film
    if !app.demo.as_ref().is_some_and(|d| d.bench_only) { app.folder_peek = Default::default(); }
    for p in app.panes.iter_mut() { for t in p.tabs.iter_mut() { t.git = None; } }
    let Some(d) = &mut app.demo else { return };
    ctx.request_repaint();
    let now = Instant::now();
    if d.t0.is_none() {
        // the first frame is being drawn: that is the start-up time
        let since = crate::START.get().map(|s| now.duration_since(*s).as_secs_f64() * 1000.0).unwrap_or(0.0);
        d.t0 = Some(now);
        d.log.push(format!("first_frame_ms\t{since:.1}"));
    }
    // the window can still change size just after it appears, and every frame of a video has the same size
    if !d.bench_only && d.writer.is_none() && d.rel(now) > 0.7 {
        let sz = ctx.content_rect().size() * ctx.pixels_per_point();
        d.start_writer(sz.x.round() as usize, sz.y.round() as usize, d.t0.unwrap_or(now));
    }
    if !d.bench_only {
        // record this frame
        let tx = d.tx.clone();
        let shot = d.shot_pending.take().map(|n| d.out.join("shots").join(format!("{:02}-{n}.png", d.step)));
        ctx.request_screenshot(move |img| {
            if let Some(p) = shot {
                let (w, h) = (img.width() as u32, img.height() as u32);
                let buf: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_array()).collect();
                if let Some(i) = image::RgbaImage::from_raw(w, h, buf) { let _ = i.save(p); }
            }
            if let Some(tx) = tx { let _ = tx.send((Instant::now(), img)); }
        });
    }
    if !d.ready_logged && !app.panes[app.focus].tab().loading {
        let d = app.demo.as_mut().unwrap();
        d.ready_logged = true;
        let since = crate::START.get().map(|s| now.duration_since(*s).as_secs_f64() * 1000.0).unwrap_or(0.0);
        d.log.push(format!("ready_ms\t{since:.0}"));
    }
    let d = app.demo.as_mut().unwrap();
    if now.duration_since(d.last_mem) >= Duration::from_millis(250) {
        d.last_mem = now;
        let t = d.rel(now);
        d.log.push(format!("mem\t{t:.2}\t{:.1}", rss_mb()));
    }
    let steps = if d.bench_only { BENCH_STEPS } else { STEPS };
    if d.step >= steps.len() {
        let mut d = app.demo.take().unwrap();
        drop(d.tx.take());
        d.stop.store(true, Relaxed);
        let out_file = if d.bench_only { d.out.clone() } else { d.out.join("timings.tsv") };
        let _ = std::fs::write(&out_file, d.log.join("\n") + "\n");
        if let Some(w) = d.writer.take() { let _ = w.join(); }
        let _ = std::fs::write(&out_file, d.log.join("\n") + "\n");
        std::process::exit(0);
    }
    let (name, act, until, hold, shot) = steps[d.step];
    let root = d.root.clone();
    match (d.acted_at, d.met_at) {
        (None, _) => {
            let t = d.rel(now);
            d.log.push(format!("scene\t{name}\t{t:.2}"));
            d.acted_at = Some(now);
            act(app, &root);
        }
        (Some(at), None) => {
            if until(app, &root) {
                let d = app.demo.as_mut().unwrap();
                let ms = now.duration_since(at).as_secs_f64() * 1000.0;
                let t = d.rel(now);
                let seen = app.panes[app.focus].tab().search.as_ref().map(|s| s.scanned).unwrap_or(0);
                d.log.push(format!("done\t{name}\t{t:.2}\t{ms:.0}\tpss={:.0}MB\tscanned={seen}", pss_mb()));
                d.met_at = Some(now);
            } else if now.duration_since(at) > Duration::from_secs(120) {
                let d = app.demo.as_mut().unwrap();
                d.log.push(format!("timeout\t{name}"));
                d.met_at = Some(now);
            }
        }
        (Some(_), Some(met)) => {
            let el = now.duration_since(met).as_secs_f32();
            if shot && !d.shot_done && el >= hold - 0.12 { d.shot_done = true; d.shot_pending = Some(name); }
            if el >= hold { d.step += 1; d.acted_at = None; d.met_at = None; d.shot_done = false; }
        }
    }
}
