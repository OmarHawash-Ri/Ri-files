// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Application state, event loop and command execution.
use crate::{
    apps,
    config::Config,
    dialogs::{self, ConfirmAct, Dialog},
    drives::{self, Drive},
    fsx,
    jobs::{self, Conflict, Job, Kind, Notify},
    model::*,
    theme::{self, Pal},
    views::{AppCache, ThumbCache},
};
use eframe::egui::{self, Context, Key, Modifiers};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        atomic::Ordering::Relaxed,
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
    time::{Duration, Instant},
};

pub struct Toast { pub text: String, pub at: Instant, pub err: bool }
pub struct JobMeta { pub handled: bool, pub finished_at: Option<Instant>, pub trash_paths: Vec<PathBuf> }

pub enum QlData { Image(usize, usize, Vec<u8>), Text(String), Doc(crate::docview::Doc), Nothing }
pub struct QuickLook { pub doc: Option<Arc<crate::docview::Doc>>, pub path: PathBuf, pub tex: Option<egui::TextureHandle>, pub text: Option<String>, pub rx: Option<Receiver<(PathBuf, QlData)>>, pub entry: Option<fsx::Entry> }

#[derive(Default)]
pub struct PreviewData { pub doc: Option<Arc<crate::docview::Doc>>, pub doc_rx: Option<std::sync::mpsc::Receiver<(PathBuf, Option<crate::docview::Doc>)>>, pub path: Option<PathBuf>, pub text: Option<String>, pub dims: Option<(u32, u32)>, pub pages: Vec<egui::TextureHandle>, pub total_pages: Option<u32>, pub rx: Option<std::sync::mpsc::Receiver<(PathBuf, Vec<egui::ColorImage>, Option<u32>)>> }

/// First readable text of a docx / xlsx / pptx / OpenDocument file.
/// Renders page images for the preview pane off-thread: PDFs page by page (pdftoppm), images as one large picture.
fn spawn_preview(path: PathBuf, pdf: bool, notify: Notify) -> std::sync::mpsc::Receiver<(PathBuf, Vec<egui::ColorImage>, Option<u32>)> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = vec![];
        let mut total = None;
        if pdf {
            if let Ok(o) = std::process::Command::new("pdfinfo").arg(&path).stdin(std::process::Stdio::null()).output() {
                total = String::from_utf8_lossy(&o.stdout).lines().find_map(|l| l.strip_prefix("Pages:").and_then(|v| v.trim().parse::<u32>().ok()));
            }
            let dir = std::env::temp_dir().join(format!("ri-files-pv-{}-{:x}", std::process::id(), { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); path.hash(&mut h); h.finish() }));
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::process::Command::new("pdftoppm").args(["-f", "1", "-l", "8", "-scale-to-x", "640", "-scale-to-y", "-1", "-png"]).arg(&path).arg(dir.join("p")).stdin(std::process::Stdio::null()).output();
            if std::fs::read_dir(&dir).is_ok_and(|mut r| r.next().is_none()) { total = crate::pdf::render_apart(&path, &dir).or(total); }
            let mut files: Vec<_> = std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
            files.sort();
            for f in files { if let Ok(i) = image::open(&f) { let i = i.to_rgba8(); out.push(egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw())); } }
            let _ = std::fs::remove_dir_all(&dir);
        } else if crate::icons::office_kind(&path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()).is_some() {
            use std::io::Read;
            if let Ok(mut z) = std::fs::File::open(&path).map_err(|_| ()).and_then(|f| zip::ZipArchive::new(f).map_err(|_| ())) {
                for n in ["docProps/thumbnail.jpeg", "docProps/thumbnail.png", "docProps/thumbnail.jpg", "Thumbnails/thumbnail.png"] {
                    let mut buf = vec![];
                    if let Ok(mut f) = z.by_name(n) { if f.read_to_end(&mut buf).is_ok() { if let Ok(i) = image::load_from_memory(&buf) { let i = i.thumbnail(900, 900).to_rgba8(); out.push(egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw())); break; } } }
                }
            }
        } else if let Ok(i) = image::open(&path) {
            let i = i.thumbnail(900, 900).to_rgba8();
            out.push(egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw()));
        }
        let _ = tx.send((path, out, total));
        notify();
    });
    rx
}

pub type TaskResult = Result<(String, Option<PathBuf>), String>;

pub struct App {
    pub cfg: Config,
    pub pal: Pal,
    pub notify: Notify,
    pub cmds: Vec<Cmd>,
    pub dialog: Option<Dialog>,
    pub focus: usize,
    pub panes: Vec<Pane>,
    pub drives: Vec<Drive>,
    drives_rx: Receiver<drives::Scan>,
    pub cfg_dirty: bool,
    pub theme_dirty: bool,
    /// The background as drawn last frame; it eases towards the settings, so a change of mix or theme fades in.
    pub bg: Option<(theme::Grid, [[f32; 3]; 2])>,
    pub thumbs: ThumbCache,
    pub apps: AppCache,
    pub jobs: Vec<(Arc<Job>, JobMeta)>,
    pub undo: Vec<UndoOp>,
    pub redo: Vec<UndoOp>,
    pub clip: Option<Clip>,
    pub cut_set: HashSet<PathBuf>,
    pub toasts: Vec<Toast>,
    pub show_sidebar: bool,
    pub typeahead: (String, Instant),
    pub ql: Option<QuickLook>,
    watcher: Option<notify::RecommendedWatcher>,
    watch_rx: Receiver<PathBuf>,
    watched: HashSet<PathBuf>,
    dirty: HashMap<PathBuf, Instant>,
    pub preview: PreviewData,
    task_tx: Sender<TaskResult>,
    task_rx: Receiver<TaskResult>,
    last_save: Instant,
    last_title: String,
    pub status_cache: HashMap<usize, (u64, String)>,
    pub ctx: Context,
    shots: Option<Shots>,
    pub demo: Option<crate::demo::Demo>,
    pub selftest: Option<crate::selftest::SelfTest>,
    /// Input the self-test wants delivered on the next frame.
    pub selftest_input: Option<Vec<egui::Event>>,
    pub new_action: (String, String),
    pub debug_menu: u8,
    pub rename: Option<RenameSt>,
    pub icons: crate::themeicons::ThemeIcons,
    pub tree: crate::tree::Tree,
    fm_rx: Receiver<crate::fmservice::Req>,
    _fm_conn: Option<()>,
    pub dnd: Option<crate::dnd_out::DndOut>,
    dnd_tried: bool,
    drag_out_started: bool,
    pub new_folder_color: Option<String>,
    pub capture: Option<&'static str>,
    pub devices: Vec<drives::Device>,
    pub remotes: Option<Vec<String>>,
    pub pal_q: String,
    pub pal_launched: String,
    pub pal_changed: Instant,
    pub pal_res: Arc<std::sync::Mutex<(String, Vec<PathBuf>)>>,
    last_win: [f32; 2],
    fonts: egui::FontDefinitions,
    font_names: HashMap<String, String>,
    font_buckets: HashSet<u32>,
    pub drawer: crate::extras::Drawer,
    pub cascade: crate::extras::Cascade,
    pub folder_peek: crate::extras::FolderPeek,
    pub throw_anim: crate::extras::ThrowAnim,
    pub kde_devices: Vec<crate::extras::KdeDevice>,
    kde_rx: Option<Receiver<Vec<crate::extras::KdeDevice>>>,
    pub bg_tex: Option<(String, Option<egui::TextureHandle>)>,
    pub welcome: Option<crate::welcome::Welcome>,
}

/// Debug harness: `RI_SHOTS=/dir` makes the app drive itself through several states and save screenshots of its own window.
pub struct Shots { dir: PathBuf, root: PathBuf, step: usize, wait: u32, asked: bool, done: Arc<std::sync::atomic::AtomicBool> }

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, start: Option<PathBuf>) -> App {
        let cfg = Config::load();
        let pal = theme::pal_for(&cfg, cfg.resolve_light(cc.egui_ctx.system_theme()));
        theme::apply(&cc.egui_ctx, &pal, cfg.ui_scale);
        cc.egui_ctx.set_fonts(theme::base_fonts());
        let ctx = cc.egui_ctx.clone();
        let notify: Notify = { let c = ctx.clone(); Arc::new(move || c.request_repaint()) };
        let (dtx, drx) = channel();
        { let n = notify.clone(); drives::watch(move |d| { let ok = dtx.send(d).is_ok(); n(); ok }); }
        let (wtx, wrx) = channel::<PathBuf>();
        let watcher = {
            let n = notify.clone();
            notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                if let Ok(ev) = res {
                    if matches!(ev.kind, notify::EventKind::Access(_)) { return; }
                    for p in ev.paths { if let Some(par) = p.parent() { let _ = wtx.send(par.to_path_buf()); } let _ = wtx.send(p); }
                    n();
                }
            }).ok()
        };
        let (ttx, trx) = channel();
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let mk = |paths: &[String], fallback: PathBuf| -> Pane {
            let mut tabs: Vec<Tab> = paths.iter().map(PathBuf::from).filter(|p| p.is_dir()).map(|p| Tab::new(p, &cfg)).collect();
            if tabs.is_empty() { tabs.push(Tab::new(fallback, &cfg)); }
            Pane { tabs, active: 0 }
        };
        let left = match &start { Some(p) => mk(&[p.to_string_lossy().into_owned()], home.clone()), None => mk(&cfg.tabs, home.clone()) };
        let right = mk(&cfg.tabs_right, home.clone());
        let p2 = mk(&[], home.clone());
        let p3 = mk(&[], home.clone());
        let use_theme = cfg.use_theme_icons;
        let (fm_tx, fm_rx) = channel();
        if std::env::var_os("RI_SELFTEST").is_none() && std::env::var_os("RI_SHOTS").is_none() && std::env::var_os("RI_DEMO").is_none() && std::env::var_os("RI_BENCH").is_none() { crate::fmservice::start_retrying(fm_tx, notify.clone()); }
        let (ktx, krx) = channel();
        { let n = notify.clone(); std::thread::spawn(move || { let _ = ktx.send(crate::extras::scan_kde_connect()); n(); }); }
        let fm_conn: Option<()> = None;
        let mut app = App {
            thumbs: ThumbCache::new(notify.clone()), apps: AppCache::default(), notify, cmds: vec![], dialog: None, focus: 0, panes: vec![left, right, p2, p3], drives: vec![], drives_rx: drx,
            cfg_dirty: false, theme_dirty: false, bg: None, jobs: vec![], undo: vec![], redo: vec![], clip: None, cut_set: HashSet::new(), toasts: vec![], show_sidebar: true,
            typeahead: (String::new(), Instant::now()), ql: None, watcher, watch_rx: wrx, watched: HashSet::new(), dirty: HashMap::new(), preview: PreviewData::default(),
            task_tx: ttx, task_rx: trx, last_save: Instant::now(), last_title: String::new(), status_cache: HashMap::new(), cfg, pal, ctx,
            new_action: (String::new(), String::new()), debug_menu: 0, rename: None, fm_rx, _fm_conn: fm_conn, dnd: None, dnd_tried: false, drag_out_started: false, tree: Default::default(), icons: crate::themeicons::ThemeIcons::new(use_theme), new_folder_color: None, capture: None, devices: vec![], remotes: None, pal_q: String::new(), pal_launched: String::new(), pal_changed: Instant::now(), pal_res: Arc::new(std::sync::Mutex::new((String::new(), vec![]))), last_win: [0.0, 0.0],
            fonts: theme::base_fonts(), font_names: HashMap::new(), font_buckets: HashSet::new(),
            drawer: crate::extras::Drawer::default(),
            cascade: crate::extras::Cascade::default(),
            folder_peek: crate::extras::FolderPeek::default(),
            throw_anim: crate::extras::ThrowAnim::default(),
            kde_devices: vec![],
            kde_rx: Some(krx),
            bg_tex: None,
            welcome: None,
            selftest_input: std::env::var_os("RI_SELFTEST").map(|_| vec![]),
            selftest: if std::env::var_os("RI_SELFTEST").is_some() { Some(crate::selftest::SelfTest::new()) } else { None },
            demo: crate::demo::Demo::from_env(start.clone()),
            shots: std::env::var_os("RI_SHOTS").map(|d| Shots { dir: PathBuf::from(d), root: start.clone().unwrap_or_default(), step: 0, wait: 0, asked: false, done: Arc::new(std::sync::atomic::AtomicBool::new(false)) }),
        };
        let harness = ["RI_SELFTEST", "RI_SHOTS", "RI_DEMO", "RI_BENCH"].iter().any(|v| std::env::var_os(v).is_some());
        if !app.cfg.welcome_done && !harness { app.welcome = Some(crate::welcome::Welcome::new(&app.cfg)); }
        if app.cfg.split && app.cfg.pane_layout == "single" { app.cfg.pane_layout = "two_cols".into(); }
        let vis = app.visible_panes();
        for pi in 0..vis { for ti in 0..app.panes[pi].tabs.len() { let (n, c) = (app.notify.clone(), &app.cfg); app.panes[pi].tabs[ti].reload(&n, c); } }
        app
    }

    pub fn visible_panes(&self) -> usize {
        match self.cfg.pane_layout.as_str() {
            "two_cols" | "two_rows" => 2,
            "three" => 3,
            "four" => 4,
            _ => if self.cfg.split { 2 } else { 1 },
        }
    }

    /// Requests from other programs over `org.freedesktop.FileManager1`.
    pub fn handle_fm(&mut self, r: crate::fmservice::Req) {
        use crate::fmservice::Req;
        match r {
            Req::Folders(ps) => {
                for p in ps.into_iter().take(8) {
                    if p.is_dir() { self.show_in_folder(p, vec![]); }
                    else if let Some(par) = p.parent().map(|x| x.to_path_buf()) { self.show_in_folder(par, vec![p]); }
                }
            }
            Req::Items(ps) => {
                // one tab per containing folder, in the order the caller gave them
                let mut groups: Vec<(PathBuf, Vec<PathBuf>)> = vec![];
                for p in ps {
                    let Some(par) = p.parent().map(|x| x.to_path_buf()) else { continue };
                    match groups.iter_mut().find(|(g, _)| *g == par) { Some((_, v)) => v.push(p), None => groups.push((par, vec![p])) }
                }
                for (par, items) in groups.into_iter().take(8) { self.show_in_folder(par, items); }
            }
            Req::Props(ps) => { if !ps.is_empty() { self.exec(Cmd::Properties(ps)); } }
        }
    }

    /// "Show in folder" from any program: bring up `folder` (reusing the tab that already shows it, else a new tab),
    /// select `items` in it and scroll to them.
    fn show_in_folder(&mut self, folder: PathBuf, items: Vec<PathBuf>) {
        if !folder.is_dir() { self.toast(&format!("{} was not found", folder.display()), true); return; }
        let existing = self.panes[self.focus].tabs.iter().position(|t| t.path == folder && t.search.is_none());
        match existing {
            Some(i) => {
                self.panes[self.focus].active = i;
                if !items.is_empty() {
                    self.select_after(items);
                    let (n, c) = (self.notify.clone(), self.cfg.clone());
                    self.panes[self.focus].tab_mut().reload(&n, &c);
                }
            }
            None => { self.exec(Cmd::NewTab(folder)); if !items.is_empty() { self.select_after(items); } }
        }
    }

    pub fn toast(&mut self, text: &str, err: bool) { self.toasts.push(Toast { text: text.to_string(), at: Instant::now(), err }); self.ctx.request_repaint(); }
    pub fn tab(&mut self) -> &mut Tab { self.panes[self.focus].tab_mut() }

    pub fn refresh_views(&mut self) {
        let cfg = &self.cfg;
        for p in &mut self.panes { for t in &mut p.tabs { t.rebuild_view(cfg); } }
    }
    pub fn reload_all(&mut self) {
        let n = self.notify.clone();
        for (pi, p) in self.panes.iter_mut().enumerate() { if pi == 1 && !self.cfg.split { continue; } for t in &mut p.tabs { if t.search.is_none() { t.reload(&n, &self.cfg); } } }
    }
    pub fn go(&mut self, p: PathBuf) {
        if !is_special(&p) {
            let s = p.to_string_lossy().into_owned();
            if !crate::archive::split(&p).is_some() { self.cfg.recent.retain(|x| x != &s); self.cfg.recent.insert(0, s); self.cfg.recent.truncate(40); self.cfg_dirty = true; }
        }
        let n = self.notify.clone();
        self.panes[self.focus].tab_mut().go(p, &n, &self.cfg);
    }

    // ---------------- per-frame polling ----------------
    fn poll(&mut self, ctx: &Context) {
        let n = self.notify.clone();
        let mut sel_changed_dirs = false;
        for p in &mut self.panes { for t in &mut p.tabs { if t.poll(&self.cfg, &n) { sel_changed_dirs = true; } } }
        if sel_changed_dirs { self.status_cache.clear(); self.ensure_glyph_fonts(self.focus); if self.cfg.split { self.ensure_glyph_fonts(1 - self.focus); } }
        let typed = crate::rtl::take_pending();
        if !typed.is_empty() { self.load_font_buckets(typed); }
        self.thumbs.poll(ctx);
        while let Ok(s) = self.drives_rx.try_recv() { self.drives = s.drives; self.devices = s.devices; self.remotes = s.remotes; for (m, e) in s.events { self.toast(&m, e); } }
        if let Some(rx) = &self.kde_rx { if let Ok(devs) = rx.try_recv() { self.kde_devices = devs; self.kde_rx = None; } }
        while let Ok(r) = self.task_rx.try_recv() {
            match r { Ok((m, nav)) => { if !m.is_empty() { self.toast(&m, false); } if let Some(p) = nav { self.go(p); } self.reload_all(); } Err(e) => self.toast(&e, true) }
        }
        // file system watcher -> debounced reloads
        let mut got = false;
        while let Ok(p) = self.watch_rx.try_recv() { self.dirty.insert(p, Instant::now()); got = true; }
        if got { ctx.request_repaint_after(Duration::from_millis(200)); }
        if !self.dirty.is_empty() {
            let now = Instant::now();
            let ready: Vec<PathBuf> = self.dirty.iter().filter(|(_, t)| now.duration_since(**t) > Duration::from_millis(180)).map(|(p, _)| p.clone()).collect();
            for d in &ready { self.dirty.remove(d); }
            if !ready.is_empty() {
                let set: HashSet<PathBuf> = ready.into_iter().collect();
                for (pi, p) in self.panes.iter_mut().enumerate() {
                    if pi == 1 && !self.cfg.split { continue; }
                    for t in &mut p.tabs { if set.contains(&t.path) && t.search.is_none() && t.rx.is_none() { t.reload(&n, &self.cfg); } }
                }
            } else { ctx.request_repaint_after(Duration::from_millis(200)); }
        }
        while let Ok(r) = self.fm_rx.try_recv() {
            self.handle_fm(r);
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(egui::UserAttentionType::Informational));
        }
        self.sync_watches();
        self.poll_jobs();
        self.poll_ql(ctx);
        self.update_preview(ctx);
        self.toasts.retain(|t| t.at.elapsed() < Duration::from_secs(4));
        ctx.request_repaint_after(Duration::from_secs(10)); // keeps "x seconds ago" fresh
        if !self.toasts.is_empty() { ctx.request_repaint_after(Duration::from_millis(500)); }
        // window title
        let title = format!("{} — Ri Files", self.panes[self.focus].tab().title());
        if title != self.last_title { ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone())); self.last_title = title; }
        {
            let (z, sc, ctrl) = ctx.input(|i| (i.zoom_delta(), i.smooth_scroll_delta.y, i.modifiers.ctrl || i.modifiers.command));
            let mut f = if (z - 1.0).abs() > 0.001 { z } else if ctrl && sc.abs() > 0.1 { 1.0 + sc * 0.004 } else { 1.0 };
            f = f.clamp(0.8, 1.25);
            if (f - 1.0).abs() > 0.001 && matches!(self.panes[self.focus].tab().mode, ViewMode::Grid | ViewMode::Photos) { self.cfg.icon_size = (self.cfg.icon_size * f).clamp(48.0, 192.0); self.cfg_dirty = true; }
        }
        if self.cfg.theme == "system" && self.cfg.resolve_light(ctx.system_theme()) != self.pal.light { self.theme_dirty = true; }
        if self.theme_dirty { self.pal = theme::pal_for(&self.cfg, self.cfg.resolve_light(ctx.system_theme())); theme::apply(ctx, &self.pal, self.cfg.ui_scale); self.theme_dirty = false; }
        if let Some(r) = ctx.input(|i| i.viewport().inner_rect) {
            let w = [r.width().round(), r.height().round()];
            if (w[0] - self.last_win[0]).abs() > 2.0 || (w[1] - self.last_win[1]).abs() > 2.0 { if self.last_win[0] > 0.0 { self.cfg.win = w; self.cfg_dirty = true; } self.last_win = w; }
        }
        if self.cfg_dirty && self.last_save.elapsed() > Duration::from_secs(1) { self.save_cfg(); }
    }

    pub fn save_cfg(&mut self) {
        self.cfg.tabs = self.panes[0].tabs.iter().filter(|t| !is_special(&t.path) && crate::archive::split(&t.path).is_none()).map(|t| t.path.to_string_lossy().into_owned()).collect();
        self.cfg.tabs_right = self.panes[1].tabs.iter().filter(|t| !is_special(&t.path) && crate::archive::split(&t.path).is_none()).map(|t| t.path.to_string_lossy().into_owned()).collect();
        self.cfg.save();
        self.cfg_dirty = false;
        self.last_save = Instant::now();
    }

    fn sync_watches(&mut self) {
        let Some(w) = self.watcher.as_mut() else { return };
        use notify::Watcher;
        let mut want: HashSet<PathBuf> = HashSet::new();
        for (pi, p) in self.panes.iter().enumerate() {
            if pi == 1 && !self.cfg.split { continue; }
            let t = p.tab();
            if !is_special(&t.path) && crate::archive::split(&t.path).is_none() && t.path.exists() { want.insert(t.path.clone()); }
        }
        for gone in self.watched.difference(&want).cloned().collect::<Vec<_>>() { let _ = w.unwatch(&gone); self.watched.remove(&gone); }
        for new in want.difference(&self.watched).cloned().collect::<Vec<_>>() { if w.watch(&new, notify::RecursiveMode::NonRecursive).is_ok() { self.watched.insert(new); } }
    }

    fn poll_jobs(&mut self) {
        let mut finished: Vec<(Arc<Job>, Vec<PathBuf>)> = vec![];
        for (j, m) in &mut self.jobs {
            if j.finished.load(Relaxed) && !m.handled { m.handled = true; m.finished_at = Some(Instant::now()); finished.push((j.clone(), m.trash_paths.clone())); }
        }
        for (j, tp) in finished {
            let err = j.error.lock().unwrap().clone();
            let res: Vec<(PathBuf, PathBuf)> = j.results.lock().unwrap().clone();
            if let Some(e) = err {
                if j.kind == Kind::Trash && !tp.is_empty() {
                    let done: HashSet<&PathBuf> = res.iter().map(|(f, _)| f).collect();
                    let left: Vec<PathBuf> = tp.iter().filter(|p| !done.contains(p) && p.exists()).cloned().collect();
                    if !left.is_empty() && self.dialog.is_none() {
                        let why = e.lines().last().unwrap_or("").rsplit(": ").next().unwrap_or("").to_string();
                        self.dialog = Some(Dialog::Confirm { title: "Cannot move to Trash".into(), msg: format!("{} item(s) cannot be moved to the Trash ({why}). Delete them permanently instead?", left.len()), act: ConfirmAct::Delete(left) });
                    }
                } else { self.toast(&format!("{}: {e}", j.title), true); }
            }
            let cancelled = j.is_cancelled();
            match j.kind {
                Kind::Copy | Kind::Extract | Kind::Compress | Kind::Convert => {
                    let made: Vec<PathBuf> = res.iter().map(|(_, t)| t.clone()).collect();
                    if !made.is_empty() { self.undo.push(UndoOp::Created(made.clone())); self.redo.clear(); self.select_after(made); }
                }
                Kind::Move => { if !res.is_empty() { self.undo.push(UndoOp::Moved(res.clone())); self.redo.clear(); } }
                Kind::Trash => { if !res.is_empty() { self.undo.push(UndoOp::Trashed(res.into_iter().map(|(f, _)| f).collect())); self.redo.clear(); } }
                Kind::Delete => {}
            }
            if cancelled { self.toast("Cancelled", false); }
            if j.merged.load(Relaxed) { self.toast("Folders were merged; that part cannot be undone", false); }
            self.reload_all();
        }
        self.jobs.retain(|(_, m)| m.finished_at.map(|t| t.elapsed() < Duration::from_secs(3)).unwrap_or(true));
        if self.jobs.iter().any(|(j, _)| !j.finished.load(Relaxed)) { self.ctx.request_repaint_after(Duration::from_millis(100)); }
    }

    pub fn select_after(&mut self, paths: Vec<PathBuf>) {
        let t = self.tab();
        t.select_paths = paths;
    }

    fn update_preview(&mut self, ctx: &Context) {
        let t = self.panes[self.focus].tab();
        let one = if t.selected.len() == 1 { t.selected.iter().next().cloned() } else { None };
        if let Some(rx) = &self.preview.rx {
            if let Ok((pp, imgs, total)) = rx.try_recv() {
                if Some(&pp) == self.preview.path.as_ref() {
                    self.preview.total_pages = total;
                    self.preview.pages = imgs.into_iter().enumerate().map(|(i, im)| ctx.load_texture(format!("pv{i}"), im, egui::TextureOptions::LINEAR)).collect();
                }
                self.preview.rx = None;
            }
        }
        if let Some(rx) = &self.preview.doc_rx {
            if let Ok((pp, d)) = rx.try_recv() {
                if Some(&pp) == self.preview.path.as_ref() { self.preview.doc = d.map(Arc::new); }
                self.preview.doc_rx = None;
            }
        }
        if self.preview.path == one { return; }
        self.preview = PreviewData { path: one.clone(), ..Default::default() };
        let Some(p) = one else { return };
        if !self.cfg.preview_pane { return; }
        let Some(e) = fsx::Entry::from_path(&p) else { return };
        match fsx::media_kind(&e) {
            fsx::Media::Image => { self.preview.dims = image::image_dimensions(&p).ok(); self.preview.rx = Some(spawn_preview(p.clone(), false, self.notify.clone())); }
            fsx::Media::Pdf => { self.preview.rx = Some(spawn_preview(p.clone(), true, self.notify.clone())); }
            fsx::Media::Text | fsx::Media::Code => {
                use std::io::Read;
                if let Ok(f) = std::fs::File::open(&p) {
                    let mut buf = Vec::new();
                    let _ = f.take(6000).read_to_end(&mut buf);
                    if !buf.iter().take(1024).any(|&b| b == 0) { self.preview.text = Some(String::from_utf8_lossy(&buf).into_owned()); }
                }
            }
            _ => {
                if crate::icons::office_kind(&e.ext).is_some() && e.ext != "csv" {
                    self.preview.rx = Some(spawn_preview(p.clone(), false, self.notify.clone()));
                }
                if crate::docview::supports(&e.ext) {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let (p2, ext, n) = (p.clone(), e.ext.clone(), self.notify.clone());
                    std::thread::spawn(move || { let d = crate::docview::load(&p2, &ext); let _ = tx.send((p2, d)); n(); });
                    self.preview.doc_rx = Some(rx);
                } else if crate::peek::is_cheap(&e.ext) { self.preview.text = crate::peek::peek(&p, &e.ext); }
            }
        }
    }

    // ---------------- quick look ----------------
    pub fn open_ql(&mut self, path: PathBuf) {
        let Some(e) = fsx::Entry::from_path(&path) else { return };
        let (tx, rx) = channel();
        let (p2, n, e2) = (path.clone(), self.notify.clone(), e.clone());
        std::thread::spawn(move || {
            let data = if let Some(d) = crate::docview::load(&p2, &e2.ext) { QlData::Doc(d) } else if let Some(t) = crate::peek::peek(&p2, &e2.ext) { QlData::Text(t) } else { match fsx::media_kind(&e2) {
                fsx::Media::Image if e2.ext != "svg" => match image::open(&p2) { Ok(img) => { let img = if img.width() > 2400 || img.height() > 2400 { img.thumbnail(2400, 2400) } else { img }; let r = img.to_rgba8(); QlData::Image(r.width() as usize, r.height() as usize, r.into_raw()) } Err(_) => QlData::Nothing },
                fsx::Media::Text | fsx::Media::Code | fsx::Media::Other if !e2.is_dir && e2.size < 50_000_000 => {
                    use std::io::Read;
                    let mut buf = Vec::new();
                    if let Ok(f) = std::fs::File::open(&p2) { let _ = f.take(100_000).read_to_end(&mut buf); }
                    if buf.is_empty() || buf.iter().take(2048).any(|&b| b == 0) { QlData::Nothing } else { QlData::Text(String::from_utf8_lossy(&buf).into_owned()) }
                }
                _ => QlData::Nothing,
            } };
            let _ = tx.send((p2, data)); n();
        });
        self.ql = Some(QuickLook { doc: None, path, tex: None, text: None, rx: Some(rx), entry: Some(e) });
    }

    fn poll_ql(&mut self, ctx: &Context) {
        if let Some(q) = &mut self.ql {
            if let Some(rx) = &q.rx {
                if let Ok((p, d)) = rx.try_recv() {
                    q.rx = None;
                    if p == q.path {
                        match d {
                            QlData::Image(w, h, rgba) => q.tex = Some(ctx.load_texture("ql", egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba), egui::TextureOptions::LINEAR)),
                            QlData::Text(t) => q.text = Some(t),
                            QlData::Doc(d) => q.doc = Some(Arc::new(d)),
                            QlData::Nothing => {}
                        }
                    }
                }
            }
        }
    }

    // ---------------- keyboard ----------------
    fn keys(&mut self, ctx: &Context) {
        // shortcut capture (Settings): the next key press becomes the binding
        if let Some(id) = self.capture {
            for (k, m) in ctx.input(|i| i.events.iter().filter_map(|e| if let egui::Event::Key { key, pressed: true, modifiers, .. } = e { Some((*key, *modifiers)) } else { None }).collect::<Vec<_>>()) {
                if k == Key::Escape { self.capture = None; ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)); } else { crate::keymap::set(&mut self.cfg, id, &crate::keymap::combo(k, m)); self.capture = None; self.cfg_dirty = true; }
            }
            return;
        }
        if self.dialog.is_some() { return; }
        let wants = ctx.egui_wants_keyboard_input();
        let (keys, copy, cut, paste, text, files): (Vec<(Key, Modifiers)>, bool, bool, bool, String, Vec<PathBuf>) = ctx.input(|i| {
            let mut ks = vec![]; let (mut c, mut x, mut v) = (false, false, false); let mut t = String::new();
            for e in &i.events {
                match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } => ks.push((*key, *modifiers)),
                    egui::Event::Copy => c = true, egui::Event::Cut => x = true, egui::Event::Paste(_) => v = true,
                    egui::Event::Text(s) => t.push_str(s),
                    _ => {}
                }
            }
            (ks, c, x, v, t, i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect())
        });
        if !files.is_empty() { let dest = self.panes[self.focus].tab().path.clone(); if !is_special(&dest) { self.start_transfer(files, dest, false); } }
        // quick look has its own keys
        if self.ql.is_some() {
            for (k, _) in &keys {
                match k {
                    Key::Escape | Key::Space | Key::F3 => { self.ql = None; }
                    Key::ArrowLeft | Key::ArrowUp => { self.tab().move_cursor(-1, false, false); self.ql_follow(); }
                    Key::ArrowRight | Key::ArrowDown => { self.tab().move_cursor(1, false, false); self.ql_follow(); }
                    _ => {}
                }
            }
            return;
        }
        for (k, m) in keys {
            let ctrl = m.ctrl || m.command;
            if k == Key::Escape { self.cmds.push(Cmd::Escape); continue; }
            // remappable commands
            let combo = crate::keymap::combo(k, m);
            if let Some(act) = crate::keymap::find(&self.cfg, &combo) {
                if act.global || !wants { (act.run)(self); }
                continue;
            }
            if wants { continue; }
            let step_v = self.panes[self.focus].tab().step_v;
            let step_h = self.panes[self.focus].tab().step_h;
            let c = &mut self.cmds;
            match k {
                Key::ArrowDown => self.tab().move_cursor(step_v, m.shift, ctrl),
                Key::ArrowUp => self.tab().move_cursor(-step_v, m.shift, ctrl),
                Key::ArrowRight => { if step_h != 0 { self.tab().move_cursor(step_h, m.shift, ctrl) } else if self.tab().cursor_entry().map(|e| e.is_dir).unwrap_or(false) { self.cmds.push(Cmd::OpenSelected) } }
                Key::ArrowLeft => { if step_h != 0 { self.tab().move_cursor(-step_h, m.shift, ctrl) } else { self.cmds.push(Cmd::Up) } }
                Key::Home => { let t = self.tab(); if !t.view.is_empty() { let d = -(t.cursor.unwrap_or(0) as isize); t.move_cursor(d, m.shift, false); } }
                Key::End => { let t = self.tab(); if !t.view.is_empty() { let d = t.view.len() as isize - 1 - t.cursor.unwrap_or(0) as isize; t.move_cursor(d, m.shift, false); } }
                Key::PageDown => self.tab().move_cursor(step_v * 12, m.shift, false),
                Key::PageUp => self.tab().move_cursor(-step_v * 12, m.shift, false),
                Key::Enter => c.push(Cmd::OpenSelected),
                Key::Backspace => c.push(Cmd::Up),
                Key::Space => { if self.typeahead.0.is_empty() { self.cmds.push(Cmd::QuickLook); } }
                _ => {}
            }
        }
        if !wants {
            if copy { self.cmds.push(Cmd::Copy); }
            if cut { self.cmds.push(Cmd::Cut); }
            if paste { self.cmds.push(Cmd::Paste); }
            let ctrl_held = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command || i.modifiers.alt);
            if !text.is_empty() && !ctrl_held && text.chars().all(|c| !c.is_control()) {
                if self.typeahead.1.elapsed() > Duration::from_millis(900) { self.typeahead.0.clear(); }
                if !(text == " " && self.typeahead.0.is_empty()) {
                    self.typeahead.0.push_str(&text);
                    self.typeahead.1 = Instant::now();
                    let q = self.typeahead.0.clone();
                    self.tab().type_ahead(&q);
                }
            }
        }
    }

    fn ql_follow(&mut self) {
        if let Some(e) = self.panes[self.focus].tab().cursor_entry().cloned() { if !e.is_dir { self.open_ql(e.path); } }
    }

    // ---------------- command execution ----------------
    pub fn exec(&mut self, cmd: Cmd) {
        let n = self.notify.clone();
        match cmd {
            Cmd::Go(p) => self.go(p),
            Cmd::NewTab(p) => { let t = Tab::new(p, &self.cfg); let pane = &mut self.panes[self.focus]; pane.tabs.push(t); pane.active = pane.tabs.len() - 1; let c = &self.cfg; pane.tab_mut().reload(&n, c); self.cfg_dirty = true; }
            Cmd::OpenNewTab(p) => { let t = Tab::new(p, &self.cfg); let pane = &mut self.panes[self.focus]; pane.tabs.push(t); let i = pane.tabs.len() - 1; let c = &self.cfg; pane.tabs[i].reload(&n, c); self.cfg_dirty = true; }
            Cmd::CloseTab(pi, ti) => {
                if pi > 1 || ti >= self.panes[pi].tabs.len() { return; }
                let pane = &mut self.panes[pi];
                if pane.tabs.len() > 1 { pane.tabs[ti].cancel_search(); pane.tabs.remove(ti); pane.active = pane.active.min(pane.tabs.len() - 1); if ti < pane.active { pane.active -= 1; } self.cfg_dirty = true; }
                else if pi == 1 { self.cfg.split = false; self.focus = 0; self.cfg_dirty = true; }
            }
            Cmd::SelectTab(pi, ti) => { if pi > 1 || ti >= self.panes[pi].tabs.len() { return; } self.focus = pi; let c = &self.cfg; let pane = &mut self.panes[pi]; pane.active = ti; if pane.tabs[ti].entries.is_empty() && pane.tabs[ti].rx.is_none() { pane.tabs[ti].reload(&n, c); } }
            Cmd::FocusPane(i) => { if i < 2 && (i == 0 || self.cfg.split) { self.focus = i; } }
            Cmd::Back => { let c = &self.cfg; self.panes[self.focus].tab_mut().go_back(&n, c); }
            Cmd::Forward => { let c = &self.cfg; self.panes[self.focus].tab_mut().go_fwd(&n, c); }
            Cmd::Up => { let c = &self.cfg; self.panes[self.focus].tab_mut().go_up(&n, c); }
            Cmd::Refresh => { let c = &self.cfg; self.panes[self.focus].tab_mut().reload(&n, c); self.drives = drives::scan(); }
            Cmd::Open(p) => self.open_path(p),
            Cmd::OpenSelected => {
                let t = self.panes[self.focus].tab();
                let sel = t.selected_entries();
                if sel.len() == 1 { let p = sel[0].path.clone(); self.open_path(p); }
                else { let (dirs, files): (Vec<_>, Vec<_>) = sel.iter().map(|e| (e.path.clone(), e.is_dir)).partition(|(_, d)| *d); for (p, _) in dirs { self.exec(Cmd::OpenNewTab(p)); } let fs: Vec<PathBuf> = files.into_iter().map(|(p, _)| p).collect(); for f in fs { self.open_path(f); } }
            }
            Cmd::OpenWith(app, paths) => { if let Err(e) = apps::open_with(&app, &paths) { self.toast(&e, true); } }
            #[cfg(windows)]
            Cmd::OpenWithPicker(paths) => { if let Some(p) = paths.first() { apps::open_with_dialog(p); } }
            #[cfg(not(windows))]
            Cmd::OpenWithPicker(paths) => { self.dialog = Some(Dialog::AppPicker { paths, query: String::new(), apps: apps::all_apps(), sel: None, always: false }); }
            Cmd::SetDefaultApp(app, path) => {
                let name = app.name.clone();
                self.apps.clear();
                self.spawn_task(move || { let m = if path.is_dir() { "inode/directory".to_string() } else { apps::mime_of(&path) }; apps::set_default(&app, &m).map(|_| (format!("{name} is now the default for {m}"), None)) });
            }
            Cmd::OpenTerminal(p) => { let p = if is_special(&p) { dirs::home_dir().unwrap_or(p) } else { p }; if let Err(e) = apps::open_terminal(&p, &self.cfg.terminal) { self.toast(&e, true); } }
            Cmd::ShowInFolder(p) => { if let Some(par) = p.parent() { let (par, sel) = (par.to_path_buf(), p.clone()); self.go(par); self.tab().want_select = Some(sel); } }
            Cmd::Copy | Cmd::Cut => {
                let cut = matches!(cmd, Cmd::Cut);
                let paths = self.panes[self.focus].tab().selection();
                if !paths.is_empty() {
                    apps::clipboard_set_files(&paths);
                    self.cut_set = if cut { paths.iter().cloned().collect() } else { HashSet::new() };
                    self.toast(&format!("{} {} item{}", if cut { "Cut" } else { "Copied" }, paths.len(), if paths.len() == 1 { "" } else { "s" }), false);
                    self.clip = Some(Clip { paths, cut });
                }
            }
            Cmd::Paste => { let d = self.panes[self.focus].tab().path.clone(); self.paste(d); }
            Cmd::PasteInto(d) => self.paste(d),
            Cmd::Trash(paths) => {
                if is_trash(&self.panes[self.focus].tab().path) { self.exec(Cmd::DeleteTrash(paths)); return; }
                if self.cfg.confirm_trash { self.dialog = Some(Dialog::Confirm { title: "Move to Trash".into(), msg: format!("Move {} item(s) to the Trash?", paths.len()), act: ConfirmAct::Trash(paths) }); } else { self.confirmed(ConfirmAct::Trash(paths)); }
            }
            Cmd::DeleteForever(paths) => { self.dialog = Some(Dialog::Confirm { title: "Delete permanently".into(), msg: format!("Permanently delete {} item(s)? This cannot be undone.", paths.len()), act: ConfirmAct::Delete(paths) }); }
            Cmd::DeleteTrash(paths) => { self.dialog = Some(Dialog::Confirm { title: "Delete permanently".into(), msg: format!("Permanently delete {} item(s) from the Trash?", paths.len()), act: ConfirmAct::DeleteTrash(paths) }); }
            Cmd::EmptyTrash => { self.dialog = Some(Dialog::Confirm { title: "Empty Trash".into(), msg: "Permanently delete everything in the Trash?".into(), act: ConfirmAct::EmptyTrash }); }
            Cmd::RestoreTrash(paths) => {
                let items = crate::trash::list();
                let mut ok = 0;
                for p in paths { if let Some(it) = items.iter().find(|i| i.file == p) { if crate::trash::restore(it).is_ok() { ok += 1; } } }
                self.toast(&format!("Restored {ok} item(s)"), false);
                self.reload_all();
            }
            Cmd::GoTrash => self.go(PathBuf::from(TRASH)),
            Cmd::Rename(p) => {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let t = self.tab();
                let inline = t.mode != ViewMode::Columns && t.search.is_none() && t.view.iter().any(|&i| t.entries[i].path == p);
                if inline {
                    if let Some(vi) = t.view.iter().position(|&i| t.entries[i].path == p) { t.selected = [p.clone()].into_iter().collect(); t.cursor = Some(vi); t.anchor = Some(vi); t.scroll_to = Some(vi); }
                    self.rename = Some(RenameSt { path: p, text: name, first: true });
                } else { self.open_prompt("Rename", "New name", name, PromptKind::Rename(p), true); }
            }
            Cmd::SetFolderColor(paths, c) => { for p in paths { let k = p.to_string_lossy().into_owned(); match &c { Some(i) => { self.cfg.folder_colors.insert(k, i.clone()); } None => { self.cfg.folder_colors.remove(&k); } } } self.cfg_dirty = true; }
            Cmd::CommitRename(p, text) => {
                self.rename = None;
                let text = text.trim().to_string();
                let cur = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if !text.is_empty() && text != cur { self.do_rename(vec![(p.clone(), p.with_file_name(&text))]); }
            }
            Cmd::MountDevice(args) => self.spawn_task(move || drives::mount_device(&args).map(|_| ("Device connected".into(), None))),
            Cmd::CloudMount(remote) => self.spawn_task(move || drives::cloud_mount(&remote).map(|p| (format!("Connected {remote}"), Some(p)))),
            Cmd::CloudUnmount(dir) => self.spawn_task(move || drives::cloud_unmount(&dir).map(|_| ("Cloud drive disconnected".into(), None))),
            Cmd::CloudSetup => { if let Err(e) = apps::open_terminal_cmd(&["rclone", "config"], &self.cfg.terminal) { self.toast(&e, true); } }
            Cmd::NewFolder => { let d = self.panes[self.focus].tab().path.clone(); if !is_special(&d) { self.open_prompt("New folder", "Folder name", "New Folder".into(), PromptKind::NewFolder(d), false); } }
            Cmd::NewFile => { let d = self.panes[self.focus].tab().path.clone(); if !is_special(&d) { self.open_prompt("New file", "File name", "New File.txt".into(), PromptKind::NewFile(d), true); } }
            Cmd::SelectAll => self.tab().select_all(),
            Cmd::InvertSel => self.tab().invert(),
            Cmd::SelectPattern => self.open_prompt("Select by pattern", "Pattern (e.g. *.jpg)", "*".into(), PromptKind::SelectPattern, false),
            Cmd::Properties(paths) => { if paths.is_empty() { return; } let st = dialogs::props_state(paths, &self.notify); self.dialog = Some(Dialog::Props(Box::new(st))); }
            Cmd::BatchRename => { let paths = self.panes[self.focus].tab().selection(); if paths.len() > 0 { self.dialog = Some(Dialog::Batch(Box::new(dialogs::BatchState::new(paths)))); } }
            Cmd::Compress(fmt) => {
                let paths = self.panes[self.focus].tab().selection();
                if paths.is_empty() { return; }
                let name = if paths.len() == 1 { paths[0].file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or("archive".into()) } else { paths[0].parent().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().into_owned()).unwrap_or("archive".into()) };
                self.dialog = Some(Dialog::Compress { paths, name, fmt });
            }
            Cmd::ExtractHere => { let a: Vec<PathBuf> = self.panes[self.focus].tab().selection().into_iter().filter(|p| crate::archive::is_archive(p)).collect(); self.start_extract(a, None); }
            Cmd::ExtractTo => {
                let a: Vec<PathBuf> = self.panes[self.focus].tab().selection().into_iter().filter(|p| crate::archive::is_archive(p)).collect();
                if let Some(f) = a.first() { let d = f.with_extension(""); self.dialog = Some(Dialog::ExtractTo { archives: a.clone(), dest: d.to_string_lossy().into_owned() }); }
            }
            Cmd::Convert => {
                let paths: Vec<PathBuf> = self.panes[self.focus].tab().selected_entries().into_iter().filter(|e| fsx::media_kind(e) == fsx::Media::Image).map(|e| e.path.clone()).collect();
                if !paths.is_empty() { self.dialog = Some(Dialog::Convert(dialogs::ConvertState { paths, fmt: jobs::ImgFmt::Jpeg, quality: 85, max_dim: "0".into() })); }
            }
            Cmd::Toast(t) => self.toast(&t, false),
            Cmd::CopyPath(paths) => { let s = paths.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join("\n"); self.ctx.copy_text(s); self.toast("Path copied", false); }
            Cmd::SetView(m) => { { let t = self.tab(); if m == ViewMode::Photos && t.mode != ViewMode::Photos && t.sort_key == fsx::SortKey::Name { t.sort_key = fsx::SortKey::Modified; t.sort_asc = false; let c = self.cfg.clone(); self.cfg.sort_key = "modified".into(); self.cfg.sort_asc = false; self.panes[self.focus].tab_mut().rebuild_view(&c); } } self.tab().mode = m; self.cfg.view = m.as_str().into(); self.cfg_dirty = true; let c = &self.cfg; let t = self.panes[self.focus].tab_mut(); t.sync_columns(&n); let _ = c; }
            Cmd::SetSort(k) => { let t = self.tab(); t.sort_key = k; self.cfg.sort_key = sort_to_str(k).into(); self.cfg_dirty = true; let c = &self.cfg; self.panes[self.focus].tab_mut().rebuild_view(c); }
            Cmd::ToggleSortDir => { let t = self.tab(); t.sort_asc = !t.sort_asc; let a = t.sort_asc; self.cfg.sort_asc = a; self.cfg_dirty = true; let c = &self.cfg; self.panes[self.focus].tab_mut().rebuild_view(c); }
            Cmd::ToggleUi(k) => { if let Some(i) = self.cfg.hidden_ui.iter().position(|h| *h == k) { self.cfg.hidden_ui.remove(i); } else { self.cfg.hidden_ui.push(k); } self.cfg_dirty = true; }
            Cmd::ToggleExtRtl => { self.cfg.show_ext_rtl = !self.cfg.show_ext_rtl; self.cfg_dirty = true; self.toast(if self.cfg.show_ext_rtl { "Arabic and Hebrew names now show their extension" } else { "Arabic and Hebrew names now hide their extension" }, false); }
            Cmd::ToggleHidden => { self.cfg.show_hidden = !self.cfg.show_hidden; self.cfg_dirty = true; self.refresh_views(); }
            Cmd::TogglePreview => { self.cfg.preview_pane = !self.cfg.preview_pane; self.preview.path = None; self.cfg_dirty = true; }
            Cmd::ToggleSplit => {
                let next = if self.visible_panes() > 1 { "single" } else { "two_cols" };
                self.exec(Cmd::SetPaneLayout(next.into()));
            }
            Cmd::SetPaneLayout(mode) => {
                let prev = self.visible_panes();
                self.cfg.pane_layout = mode.clone();
                self.cfg.split = mode != "single";
                let vis = self.visible_panes();
                let cur_dir = self.panes[0].tab().path.clone();
                for pi in prev..vis {
                    let c = &self.cfg;
                    self.panes[pi].tabs = vec![Tab::new(cur_dir.clone(), c)];
                    self.panes[pi].active = 0;
                    self.panes[pi].tab_mut().reload(&n, c);
                }
                if self.focus >= vis { self.focus = 0; }
                self.cfg_dirty = true;
            }
            Cmd::SaveLayout => self.open_prompt("Save pane layout", "Layout name", "Workspace".into(), PromptKind::SaveLayout, false),
            Cmd::LoadLayout(name) => {
                if let Some(lay) = self.cfg.saved_layouts.get(&name).cloned() {
                    self.cfg.pane_layout = lay.mode.clone();
                    self.cfg.split = lay.mode != "single";
                    let vis = self.visible_panes();
                    for pi in 0..vis {
                        let p = lay.paths.get(pi).map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or_else(|| self.panes[0].tab().path.clone());
                        let c = &self.cfg;
                        self.panes[pi].tabs = vec![Tab::new(p, c)];
                        self.panes[pi].active = 0;
                        self.panes[pi].tab_mut().reload(&n, c);
                    }
                    self.focus = 0;
                    self.cfg_dirty = true;
                    self.toast(&format!("Loaded layout “{name}”"), false);
                }
            }
            Cmd::DeleteLayout(name) => { self.cfg.saved_layouts.remove(&name); self.cfg_dirty = true; }
            Cmd::ToggleDrawer => { self.drawer.open = !self.drawer.open; }
            Cmd::AddToDrawer(paths) => { let n = paths.len(); self.drawer.add(paths); self.toast(&format!("Added {n} item(s) to Drawer"), false); }
            Cmd::FreeUpSpace => {
                let root = self.panes[self.focus].tab().path.clone();
                let root = if is_special(&root) { dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")) } else { root };
                let st = crate::extras::start_clean_scan(root, &self.notify);
                self.dialog = Some(Dialog::FreeUpSpace(Box::new(st)));
            }
            Cmd::AddWebBookmark => {
                self.dialog = Some(Dialog::AddBookmark { title: String::new(), url: String::new(), collection: "Links".into() });
            }
            Cmd::RemoveWebBookmark(i) => {
                if i < self.cfg.web_bookmarks.len() { self.cfg.web_bookmarks.remove(i); self.cfg_dirty = true; }
            }
            Cmd::KdeSend(id, paths) => {
                self.spawn_task(move || crate::extras::kde_connect_send(&id, &paths).map(|m| (m, None)));
            }
            Cmd::SetFolderEmblem(paths, em) => {
                for p in paths {
                    let k = p.to_string_lossy().into_owned();
                    match &em { Some(e) => { self.cfg.folder_emblems.insert(k, e.clone()); } None => { self.cfg.folder_emblems.remove(&k); } }
                }
                self.cfg_dirty = true;
            }
            Cmd::ToggleSidebar => self.show_sidebar = !self.show_sidebar,
            Cmd::Pin(p) => { let s = p.to_string_lossy().into_owned(); if !self.cfg.pinned.contains(&s) { self.cfg.pinned.push(s); self.cfg_dirty = true; } }
            Cmd::Unpin(s) => { self.cfg.pinned.retain(|x| x != &s); self.cfg_dirty = true; }
            Cmd::SetTag(paths, t) => { for p in paths { let k = p.to_string_lossy().into_owned(); match t { Some(v) => { self.cfg.tags.insert(k, v); } None => { self.cfg.tags.remove(&k); } } } self.cfg_dirty = true; self.refresh_views(); }
            Cmd::FilterTag(t) => { let tab = self.tab(); tab.tag_filter = if tab.tag_filter == Some(t) { None } else { Some(t) }; let c = &self.cfg; self.panes[self.focus].tab_mut().rebuild_view(c); }
            Cmd::Undo => self.undo(),
            Cmd::Redo => self.redo(),
            Cmd::Palette => self.dialog = Some(Dialog::Palette { query: String::new(), sel: 0 }),
            Cmd::Settings => self.dialog = Some(Dialog::Settings),
            Cmd::Shortcuts => self.dialog = Some(Dialog::Shortcuts),
            Cmd::About => self.dialog = Some(Dialog::About),
            Cmd::Welcome => { self.dialog = None; self.ql = None; self.welcome = Some(crate::welcome::Welcome::new(&self.cfg)); }
            Cmd::StartSearch => { let d = self.panes[self.focus].tab().path.clone(); if !is_trash(&d) { self.dialog = Some(Dialog::Search { text: String::new(), content: false, regex: false, category: String::new(), recursive: true }); } }
            Cmd::CloseSearch => { let c = &self.cfg; self.panes[self.focus].tab_mut().reload(&n, c); }
            Cmd::QuickLook => { if self.ql.is_some() { self.ql = None; } else if let Some(e) = self.panes[self.focus].tab().cursor_entry().cloned() { if !e.is_dir { self.open_ql(e.path); } } }
            Cmd::Drop(paths, dest, copy) => {
                if is_special(&dest) { return; }
                if is_trash(&self.panes[self.focus].tab().path) { return; }
                if paths.iter().all(|p| p.parent() == Some(dest.as_path())) && !copy { return; }
                self.start_transfer(paths, dest, !copy);
            }
            Cmd::Mount(dev) => self.spawn_task(move || drives::mount(&dev).map(|p| (format!("Mounted at {}", p.display()), Some(p)))),
            Cmd::Unmount(dev) => self.spawn_task(move || drives::unmount(&dev).map(|_| ("Unmounted".into(), None))),
            Cmd::Eject(dev) => self.spawn_task(move || drives::eject(&dev).map(|_| ("Safe to remove".into(), None))),
            Cmd::Connect => self.dialog = Some(Dialog::Connect { uri: String::new(), user: String::new(), pass: String::new(), busy: None, err: String::new() }),
            Cmd::Disconnect(p) => self.spawn_task(move || drives::disconnect(&p).map(|_| ("Disconnected".into(), None))),
            Cmd::FolderSizes => { let t = self.panes[self.focus].tab_mut(); t.compute_folder_sizes(&n); }
            Cmd::CopyToOther | Cmd::MoveToOther => {
                let vis = self.visible_panes();
                if vis < 2 { return; }
                let mv = matches!(cmd, Cmd::MoveToOther);
                let other = (self.focus + 1) % vis;
                let dest = self.panes[other].tab().path.clone();
                let sel = self.panes[self.focus].tab().selection();
                if !sel.is_empty() && !is_special(&dest) { self.start_transfer(sel, dest, mv); }
            }
            Cmd::SaveSession => self.open_prompt("Save session", "Session name", "My session".into(), PromptKind::SaveSession, false),
            Cmd::OpenSession(name) => { if let Some(v) = self.cfg.sessions.get(&name).cloned() { for p in v { self.exec(Cmd::OpenNewTab(PathBuf::from(p))); } } }
            Cmd::DeleteSession(name) => { self.cfg.sessions.remove(&name); self.cfg_dirty = true; }
            Cmd::NewWindow => { if let Ok(exe) = std::env::current_exe() { let mut c = std::process::Command::new(exe); c.arg("--new-window").arg(self.panes[self.focus].tab().path.clone()); let _ = c.spawn(); } }
            Cmd::EditPath => { let t = self.tab(); t.edit_path = Some(t.path.to_string_lossy().into_owned()); t.focus_path = true; }
            Cmd::FocusFilter => { self.tab().focus_filter = true; }
            Cmd::Escape => {
                if self.rename.is_some() { self.rename = None; return; }
                if self.ctx.egui_wants_keyboard_input() { let t = self.tab(); if t.edit_path.is_some() { t.edit_path = None; } else if !t.filter.is_empty() { t.filter.clear(); let c = &self.cfg; self.panes[self.focus].tab_mut().rebuild_view(c); } return; }
                let t = self.tab();
                if t.search.is_some() { self.exec(Cmd::CloseSearch); } else if !t.filter.is_empty() { t.filter.clear(); let c = &self.cfg; self.panes[self.focus].tab_mut().rebuild_view(c); } else if t.tag_filter.is_some() { t.tag_filter = None; let c = &self.cfg; self.panes[self.focus].tab_mut().rebuild_view(c); } else { t.clear_selection(); }
            }
            Cmd::RunAction(i, paths, dir) => {
                if let Some(ac) = self.cfg.actions.get(i).cloned() {
                    let dir = if dir.is_dir() { dir } else { dirs::home_dir().unwrap_or("/".into()) };
                    let r = crate::sys::shell(&ac[1]).args(&paths).current_dir(&dir).env("RI_DIR", &dir)
                        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
                    match r { Ok(_) => self.toast(&format!("Ran “{}”", ac[0]), false), Err(e) => self.toast(&format!("{}: {e}", ac[0]), true) }
                }
            }
            Cmd::DiskUsage(dir) => {
                if is_special(&dir) { return; }
                let (tx, rx) = channel();
                let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
                let (d2, c2, n2) = (dir.clone(), cancel.clone(), self.notify.clone());
                std::thread::spawn(move || {
                    if let Ok(rd) = std::fs::read_dir(&d2) {
                        for e in rd.flatten() {
                            if c2.load(Relaxed) { return; }
                            let name = e.file_name().to_string_lossy().into_owned();
                            let Ok(m) = e.metadata() else { continue };
                            let size = if m.is_dir() { fsx::dir_size(&e.path(), &c2).0 } else { m.len() };
                            let _ = tx.send((name, size, m.is_dir())); n2();
                        }
                    }
                    let _ = tx.send((String::new(), 0, false)); n2();
                });
                self.dialog = Some(Dialog::DiskUsage { dir, rx, items: vec![], running: true, cancel });
            }
            Cmd::OpenSelectedRename => { let s = self.panes[self.focus].tab().selection(); if s.len() == 1 { self.exec(Cmd::Rename(s[0].clone())); } else if s.len() > 1 { self.exec(Cmd::BatchRename); } }
            Cmd::TrashSelected => { let s = self.panes[self.focus].tab().selection(); if !s.is_empty() { self.exec(Cmd::Trash(s)); } }
            Cmd::PropertiesSelected => { let s = self.panes[self.focus].tab().selection(); let s = if s.is_empty() { vec![self.panes[self.focus].tab().path.clone()] } else { s }; self.exec(Cmd::Properties(s)); }
        }
    }

    pub fn open_path(&mut self, p: PathBuf) {
        if crate::archive::is_archive(&p) && p.is_file() && crate::archive::split(&p).is_none() { self.go(crate::archive::join(&p, "")); return; }
        if let Some((arch, inner)) = crate::archive::split(&p) {
            // is it a directory inside the archive?
            let is_dir = self.panes[self.focus].tab().entries.iter().find(|e| e.path == p).map(|e| e.is_dir).unwrap_or(false);
            if is_dir { self.go(p); return; }
            let tmp = std::env::temp_dir().join(format!("ri-files-{}", std::process::id()));
            let (tx, n) = (self.task_tx.clone(), self.notify.clone());
            std::thread::spawn(move || {
                let r = crate::archive::extract(&arch, &[inner], &tmp).and_then(|v| v.first().cloned().ok_or("empty".to_string())).and_then(|f| apps::open_default(&f).map(|_| (String::new(), None)));
                let _ = tx.send(r); n();
            });
            return;
        }
        if p.is_dir() { self.go(p); return; }
        if is_special(&p) { self.go(p); return; }
        crate::recent::note_file(&mut self.cfg, &p); self.cfg_dirty = true;
        if let Err(e) = apps::open_default(&p) { self.toast(&e, true); }
    }

    pub fn spawn_task(&mut self, f: impl FnOnce() -> TaskResult + Send + 'static) {
        let (tx, n) = (self.task_tx.clone(), self.notify.clone());
        std::thread::spawn(move || { let _ = tx.send(f()); n(); });
    }

    // ---------------- transfers ----------------
    pub fn paste(&mut self, dest: PathBuf) {
        if is_special(&dest) { return; }
        let sys = apps::clipboard_get_files();
        let (paths, cut) = if !sys.is_empty() { let cut = self.clip.as_ref().map(|c| c.cut && c.paths == sys).unwrap_or(false); (sys, cut) } else if let Some(c) = &self.clip { (c.paths.clone(), c.cut) } else { return };
        if paths.is_empty() { return; }
        self.start_transfer(paths, dest, cut);
        if cut { self.clip = None; self.cut_set.clear(); }
    }

    pub fn start_transfer(&mut self, sources: Vec<PathBuf>, dest: PathBuf, mv: bool) {
        let sources: Vec<PathBuf> = sources.into_iter().filter(|s| std::fs::symlink_metadata(s).is_ok() || crate::archive::split(s).is_some()).collect();
        if sources.is_empty() { return; }
        if crate::archive::split(&dest).is_some() { self.toast("Archives are read-only here", true); return; }
        let same_dir = sources.iter().all(|s| s.parent() == Some(dest.as_path()));
        let names = jobs::conflicts(&sources, &dest);
        if same_dir && !mv { self.run_transfer(sources, dest, false, Conflict::Rename); return; }
        if !names.is_empty() && !(mv && same_dir) {
            match self.cfg.conflict.as_str() {
                "rename" => self.run_transfer(sources, dest, mv, Conflict::Rename),
                "overwrite" => self.run_transfer(sources, dest, mv, Conflict::Overwrite),
                "skip" => self.run_transfer(sources, dest, mv, Conflict::Skip),
                _ => self.dialog = Some(Dialog::Conflict { sources, dest, mv, names }),
            }
            return;
        }
        self.run_transfer(sources, dest, mv, Conflict::Rename);
    }

    pub fn run_transfer(&mut self, sources: Vec<PathBuf>, dest: PathBuf, mv: bool, policy: Conflict) {
        let title = format!("{} {} item{} to {}", if mv { "Moving" } else { "Copying" }, sources.len(), if sources.len() == 1 { "" } else { "s" }, dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| dest.display().to_string()));
        let job = Job::new(title, if mv { Kind::Move } else { Kind::Copy });
        job.verify.store(self.cfg.verify_copy, Relaxed);
        job.limit_bps.store(self.cfg.speed_limit_mb as u64 * 1024 * 1024, Relaxed);
        self.jobs.push((job.clone(), JobMeta { handled: false, finished_at: None, trash_paths: vec![] }));
        jobs::run(job, self.notify.clone(), move |j| jobs::copy_move(j, &sources, &dest, mv, policy));
    }

    pub fn start_extract(&mut self, archives: Vec<PathBuf>, dest: Option<PathBuf>) {
        if archives.is_empty() { return; }
        let job = Job::new(format!("Extracting {} archive{}", archives.len(), if archives.len() == 1 { "" } else { "s" }), Kind::Extract);
        self.jobs.push((job.clone(), JobMeta { handled: false, finished_at: None, trash_paths: vec![] }));
        jobs::run(job, self.notify.clone(), move |j| jobs::extract_job(j, &archives, |a| {
            if let Some(d) = &dest { return d.clone(); }
            let stem = a.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let stem = stem.trim_end_matches(".gz").trim_end_matches(".tar").trim_end_matches(".tgz").trim_end_matches(".xz").trim_end_matches(".zst").trim_end_matches(".bz2");
            let stem = Path::new(stem).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or(stem.to_string());
            fsx::unique_name(a.parent().unwrap_or(Path::new(".")), &stem)
        }));
    }

    pub fn start_compress(&mut self, paths: Vec<PathBuf>, name: String, fmt: crate::archive::Format) {
        let dir = paths[0].parent().unwrap_or(Path::new(".")).to_path_buf();
        let out = fsx::unique_name(&dir, &format!("{}.{}", name.trim(), fmt.ext()));
        let job = Job::new(format!("Compressing to {}", out.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()), Kind::Compress);
        self.jobs.push((job.clone(), JobMeta { handled: false, finished_at: None, trash_paths: vec![] }));
        jobs::run(job, self.notify.clone(), move |j| jobs::compress_job(j, &paths, &out, fmt));
    }

    pub fn start_convert(&mut self, paths: Vec<PathBuf>, fmt: jobs::ImgFmt, quality: u8, max_dim: u32) {
        let job = Job::new(format!("Converting {} image{}", paths.len(), if paths.len() == 1 { "" } else { "s" }), Kind::Convert);
        self.jobs.push((job.clone(), JobMeta { handled: false, finished_at: None, trash_paths: vec![] }));
        jobs::run(job, self.notify.clone(), move |j| jobs::convert_job(j, &paths, fmt, quality, max_dim));
    }

    pub fn confirmed(&mut self, act: ConfirmAct) {
        match act {
            ConfirmAct::Trash(paths) => {
                if self.cfg.throw_to_trash && !paths.is_empty() {
                    let from = self.ctx.pointer_latest_pos().unwrap_or_else(|| self.ctx.content_rect().center());
                    self.throw_anim.launch(from, paths.len());
                }
                let job = Job::new(format!("Moving {} item(s) to Trash", paths.len()), Kind::Trash);
                self.jobs.push((job.clone(), JobMeta { handled: false, finished_at: None, trash_paths: paths.clone() }));
                jobs::run(job, self.notify.clone(), move |j| jobs::trash_paths(j, &paths));
            }
            ConfirmAct::Delete(paths) => {
                let job = Job::new(format!("Deleting {} item(s)", paths.len()), Kind::Delete);
                self.jobs.push((job.clone(), JobMeta { handled: false, finished_at: None, trash_paths: vec![] }));
                jobs::run(job, self.notify.clone(), move |j| jobs::delete_forever(j, &paths));
            }
            ConfirmAct::DeleteTrash(paths) => {
                let items = crate::trash::list();
                for p in paths { if let Some(it) = items.iter().find(|i| i.file == p) { if let Err(e) = crate::trash::delete_forever(it) { self.toast(&format!("{}: {e}", it.name), true); } } }
                self.reload_all();
            }
            ConfirmAct::EmptyTrash => { match crate::trash::empty() { Ok(_) => self.toast("Trash emptied", false), Err(e) => self.toast(&e, true) } self.reload_all(); }
        }
    }

    pub fn prompt_done(&mut self, kind: PromptKind, value: String) {
        let v = value.trim().to_string();
        if v.is_empty() { return; }
        match kind {
            PromptKind::Rename(p) => { let to = p.with_file_name(&v); self.do_rename(vec![(p, to)]); }
            PromptKind::NewFolder(d) => {
                let p = d.join(&v);
                match std::fs::create_dir(&p) { Ok(_) => { if let Some(c) = self.new_folder_color.take() { self.cfg.folder_colors.insert(p.to_string_lossy().into_owned(), c); self.cfg_dirty = true; } self.undo.push(UndoOp::Created(vec![p.clone()])); self.redo.clear(); self.select_after(vec![p]); self.reload_all(); } Err(e) => self.toast(&format!("Cannot create folder: {e}"), true) }
            }
            PromptKind::NewFile(d) => {
                let p = d.join(&v);
                match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) { Ok(_) => { self.undo.push(UndoOp::Created(vec![p.clone()])); self.redo.clear(); self.select_after(vec![p]); self.reload_all(); } Err(e) => self.toast(&format!("Cannot create file: {e}"), true) }
            }
            PromptKind::SelectPattern => self.tab().select_pattern(&v, false),
            PromptKind::SaveSession => { let tabs: Vec<String> = self.panes[self.focus].tabs.iter().map(|t| t.path.to_string_lossy().into_owned()).collect(); self.cfg.sessions.insert(v, tabs); self.cfg_dirty = true; self.toast("Session saved", false); }
            PromptKind::SaveLayout => {
                let vis = self.visible_panes();
                let paths = (0..vis).map(|pi| self.panes[pi].tab().path.to_string_lossy().into_owned()).collect();
                self.cfg.saved_layouts.insert(v, crate::config::SavedLayout { mode: self.cfg.pane_layout.clone(), paths });
                self.cfg_dirty = true;
                self.toast("Layout saved", false);
            }
        }
    }

    pub fn do_rename(&mut self, pairs: Vec<(PathBuf, PathBuf)>) {
        match jobs::rename_many(&pairs) {
            Ok(done) if !done.is_empty() => { let sel: Vec<PathBuf> = done.iter().map(|(_, t)| t.clone()).collect(); self.undo.push(UndoOp::Moved(done)); self.redo.clear(); self.select_after(sel); self.reload_all(); }
            Ok(_) => {}
            Err(e) => self.toast(&format!("Rename failed: {e}"), true),
        }
    }

    pub fn connected(&mut self, uri: String) {
        self.toast("Connected", false);
        self.drives = drives::scan();
        let host = uri.split("://").nth(1).unwrap_or("").split('/').next().unwrap_or("").rsplit('@').next().unwrap_or("").to_string();
        if let Some((_, p)) = drives::network_mounts().into_iter().find(|(l, _)| l.contains(&host)) { self.go(p); }
        if !self.cfg.remotes.contains(&uri) { self.cfg.remotes.push(uri); self.cfg_dirty = true; }
    }

    pub fn run_search(&mut self, text: String, content: bool, regex: bool) {
        let n = self.notify.clone();
        let hidden = self.cfg.show_hidden;
        self.panes[self.focus].tab_mut().start_search(text, content, regex, hidden, &n);
    }

    pub fn run_search_ext(&mut self, text: String, content: bool, regex: bool, category: String, recursive: bool) {
        let n = self.notify.clone();
        let hidden = self.cfg.show_hidden;
        self.panes[self.focus].tab_mut().start_search_ext(text, content, regex, hidden, category, recursive, &n);
    }

    // ---------------- undo / redo ----------------
    fn invert(&mut self, op: UndoOp) -> Result<UndoOp, String> {
        match op {
            UndoOp::Moved(pairs) => {
                let rev: Vec<(PathBuf, PathBuf)> = pairs.iter().map(|(a, b)| (b.clone(), a.clone())).collect();
                if rev.iter().all(|(a, _)| a.parent() == rev[0].0.parent()) && rev.iter().all(|(a, b)| a.parent() == b.parent()) { jobs::rename_many(&rev).map(|_| ())?; } else { for (a, b) in &rev { jobs::move_exact(a, b)?; } }
                Ok(UndoOp::Moved(rev))
            }
            UndoOp::Trashed(paths) => { for p in &paths { crate::trash::restore_original(p)?; } Ok(UndoOp::Created(paths)) }
            UndoOp::Created(paths) => { crate::trash::trash(&paths)?; Ok(UndoOp::Trashed(paths)) }
        }
    }
    fn undo(&mut self) {
        let Some(op) = self.undo.pop() else { self.toast("Nothing to undo", false); return };
        match self.invert(op.clone()) { Ok(r) => { self.redo.push(r); self.toast("Undone", false); } Err(e) => { self.toast(&format!("Undo failed: {e}"), true); } }
        self.reload_all();
    }
    fn redo(&mut self) {
        let Some(op) = self.redo.pop() else { self.toast("Nothing to redo", false); return };
        match self.invert(op.clone()) { Ok(r) => { self.undo.push(r); self.toast("Redone", false); } Err(e) => { self.toast(&format!("Redo failed: {e}"), true); } }
        self.reload_all();
    }
}

/// Loads a system font only when file names contain glyphs the built-in fonts lack (CJK, Arabic, Thai …).
/// A system font that covers `c`. egui cannot choose a weight inside a variable font, so fonts whose *default* instance is Thin/Light/Black
/// (Noto Sans Hebrew is one) are skipped in favour of a regular-weight sans; falls back to whatever fontconfig matches.
#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn pick_system_font(c: char) -> Option<(String, u32)> {
    #[cfg(windows)]
    const FILES: &[&str] = &["msyh.ttc", "YuGothM.ttc", "meiryo.ttc", "malgun.ttf", "msjh.ttc", "simsun.ttc", "Nirmala.ttc", "Nirmala.ttf", "seguisym.ttf", "segoeui.ttf"];
    #[cfg(target_os = "macos")]
    const FILES: &[&str] = &["Hiragino Sans GB.ttc", "ヒラギノ角ゴシック W4.ttc", "AppleSDGothicNeo.ttc", "PingFang.ttc", "STHeiti Medium.ttc", "Supplemental/Arial Unicode.ttf", "Apple Symbols.ttf"];
    #[cfg(windows)]
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts");
    #[cfg(target_os = "macos")]
    let dir = PathBuf::from("/System/Library/Fonts");
    let covers = |p: &PathBuf| -> Option<u32> {
        use skrifa::MetadataProvider;
        let bytes = std::fs::read(p).ok()?;
        (0..16).map_while(|i| skrifa::FontRef::from_index(&bytes, i).ok().map(|f| (i, f))).find(|(i, f)| f.charmap().map(c).is_some() && crate::theme::font_ok(&bytes, *i)).map(|(i, _)| i)
    };
    FILES.iter().map(|f| dir.join(f)).find_map(|p| covers(&p).map(|i| (p.to_string_lossy().into_owned(), i)))
}

#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn pick_system_font(c: char) -> Option<(String, u32)> {
    use std::process::Command;
    const PREFS: &[&str] = &["IBM Plex Sans", "Noto Sans", "DejaVu Sans", "Liberation Sans", "FreeSans", "Arimo", "Open Sans", "Roboto", "Cantarell"];
    const BAD_DEFAULT: &[&str] = &["thin", "light", "hairline", "black", "heavy", "ultra"];
    let out = Command::new("fc-list").args([&format!(":charset={:x}", c as u32), "-f", "%{file}|%{index}|%{family}|%{style}\n"]).output().ok();
    let mut best: Option<(i32, String, u32)> = None;
    if let Some(o) = out {
        for l in String::from_utf8_lossy(&o.stdout).lines() {
            let mut f = l.split('|');
            let (Some(file), Some(idx), Some(fam), Some(style)) = (f.next(), f.next(), f.next(), f.next()) else { continue };
            let lower = file.to_lowercase();
            if !(lower.ends_with(".ttf") || lower.ends_with(".otf") || lower.ends_with(".ttc")) { continue; }
            let fam_l = fam.to_lowercase();
            if BAD_DEFAULT.iter().any(|w| fam_l.contains(w)) || fam_l.contains("mono") || fam_l.contains("serif") && !fam_l.contains("sans") { continue; }
            let sty = style.split(',').next().unwrap_or("").trim().to_lowercase();
            if sty != "medium" && sty != "regular" && sty != "book" { continue; }
            let first = fam.split(',').next().unwrap_or("").trim();
            let Some(rank) = PREFS.iter().position(|p| first.starts_with(p)) else { continue };
            let score = 100 - rank as i32 * 10 - if file.contains('[') { 1 } else { 0 } + if sty == "medium" { 5 } else { 0 };
            // fontconfig packs a variable-font instance into the high 16 bits; the font number is the low 16
            let idx: u32 = idx.trim().parse::<u32>().unwrap_or(0) & 0xFFFF;
            if best.as_ref().map(|b| score > b.0).unwrap_or(true) { best = Some((score, file.to_string(), idx)); }
        }
    }
    if let Some((_, f, i)) = best { return Some((f, i)); }
    let o = Command::new("fc-match").args(["-f", "%{file}|%{index}", &format!("sans:charset={:x}", c as u32)]).output().ok()?;
    let s = String::from_utf8_lossy(&o.stdout).to_string();
    let (path, idx) = s.split_once('|').unwrap_or((&s, "0"));
    if path.is_empty() { return None; }
    Some((path.to_string(), idx.trim().parse::<u32>().unwrap_or(0) & 0xFFFF))
}

/// Scripts the bundled IBM Plex Sans fonts already cover (Latin, Greek, Cyrillic, Hebrew, Arabic incl. presentation forms, Thai, Devanagari).
fn bundled_covers(c: char) -> bool {
    matches!(c as u32, 0x0000..=0x052F | 0x0590..=0x06FF | 0x0750..=0x077F | 0x0900..=0x097F | 0x0E00..=0x0E7F | 0x1E00..=0x1EFF | 0xFB1D..=0xFB4F | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF)
}

pub fn needs_glyph_font(c: char) -> bool {
    if bundled_covers(c) { return false; } (c as u32) > 0x2FF && !matches!(c as u32, 0x2000..=0x206F | 0x2190..=0x21FF | 0x2500..=0x25FF) }

impl App {
    fn ensure_glyph_fonts(&mut self, tab_idx: usize) {
        let mut buckets: Vec<char> = vec![];
        let t = &self.panes[tab_idx].tab();
        for e in t.entries.iter().take(4000) {
            for c in e.name.chars() { if needs_glyph_font(c) { let b = (c as u32) >> 7; if !self.font_buckets.contains(&b) && !buckets.iter().any(|x| (*x as u32) >> 7 == b) { buckets.push(c); } } }
            if buckets.len() > 12 { break; }
        }
        self.load_font_buckets(buckets);
    }

    /// Loads one system font for each unicode block (128 chars) in `buckets`, so names and typed text in any script have glyphs.
    pub fn load_font_buckets(&mut self, buckets: Vec<char>) {
        let buckets: Vec<char> = buckets.into_iter().filter(|c| !self.font_buckets.contains(&((*c as u32) >> 7))).collect();
        if buckets.is_empty() { return; }
        let mut changed = false;
        for c in buckets {
            self.font_buckets.insert((c as u32) >> 7);
            if self.font_names.len() >= 12 { break; }
            let Some((path, idx)) = pick_system_font(c) else { continue };
            if self.font_names.contains_key(&path) { continue; }
            let Ok(bytes) = std::fs::read(&path) else { continue };
            if !crate::theme::font_ok(&bytes, idx) { continue; }
            let mut fd = egui::FontData::from_owned(bytes);
            fd.index = idx;
            let name = format!("sys-{}", self.font_names.len());
            self.fonts.font_data.insert(name.clone(), Arc::new(fd));
            self.fonts.families.get_mut(&egui::FontFamily::Proportional).unwrap().push(name.clone());
            self.font_names.insert(path, name);
            changed = true;
        }
        if changed { self.ctx.set_fonts(self.fonts.clone()); }
    }
}

type Step = (&'static str, fn(&mut App));
fn root(a: &App) -> PathBuf { a.shots.as_ref().map(|s| s.root.clone()).unwrap_or_default() }
const STEPS: &[Step] = &[
    ("01-details", |_| {}),
    ("02-grid", |a| a.exec(Cmd::SetView(ViewMode::Grid))),
    ("03-list", |a| a.exec(Cmd::SetView(ViewMode::List))),
    ("04-columns", |a| a.exec(Cmd::SetView(ViewMode::Columns))),
    ("05-preview", |a| { a.exec(Cmd::SetView(ViewMode::Details)); a.cfg.preview_pane = true; a.tab().select_only(3); }),
    ("06-split", |a| { a.cfg.preview_pane = false; a.exec(Cmd::ToggleSplit); }),
    ("07-palette", |a| { a.exec(Cmd::ToggleSplit); a.dialog = Some(Dialog::Palette { query: "view".into(), sel: 0 }); }),
    ("08-settings", |a| { a.dialog = Some(Dialog::Settings); }),
    ("09-props", |a| { a.dialog = None; let p = a.tab().selection(); a.exec(Cmd::Properties(p)); }),
    ("10-batch", |a| { a.dialog = None; a.tab().select_all(); a.exec(Cmd::BatchRename); }),
    ("11-light", |a| { a.dialog = None; a.cfg.theme = "light".into(); a.theme_dirty = true; a.exec(Cmd::SetView(ViewMode::Grid)); }),
    ("12-cjk", |a| { a.cfg.theme = "dark".into(); a.theme_dirty = true; a.cfg.show_hidden = true; a.tab().clear_selection(); a.tab().filter = "\u{306e}".into(); let c = a.cfg.clone(); a.panes[0].tab_mut().rebuild_view(&c); a.exec(Cmd::SetView(ViewMode::Details)); }),
    ("13-thumbs", |a| { a.tab().filter.clear(); let r = root(a); a.exec(Cmd::Go(r.join("Photos"))); a.exec(Cmd::SetView(ViewMode::Grid)); a.cfg.preview_pane = true; }),
    ("14-image-preview", |a| { a.tab().select_only(2); }),
    ("15-text-preview", |a| { let r = root(a); a.exec(Cmd::Go(r.join("Documents"))); a.exec(Cmd::SetView(ViewMode::Details)); }),
    ("16-text-selected", |a| { a.tab().select_only(1); }),
    ("17-archive", |a| { a.cfg.preview_pane = false; let r = root(a); a.exec(Cmd::Go(r.join("archive.zip!/Documents"))); }),
    ("18-trash", |a| a.exec(Cmd::GoTrash)),
    ("17c-rename-inline", |a| { let r = root(a); a.exec(Cmd::Go(r)); }),
    ("17d-rename-edit", |a| { a.dialog = None; a.cfg.show_hidden = false; a.tab().select_only(7); let p = a.tab().selection(); if let Some(p) = p.first() { a.exec(Cmd::Rename(p.clone())); } }),
    ("17e-rename-grid", |a| { a.rename = None; a.exec(Cmd::SetView(ViewMode::Grid)); let p = a.tab().selection(); if let Some(p) = p.first() { a.exec(Cmd::Rename(p.clone())); } }),
    ("17f-folder-colors", |a| { a.rename = None; let r = root(a); a.exec(Cmd::Go(r.clone())); a.exec(Cmd::SetView(ViewMode::Grid)); let names = ["Documents", "Music", "Photos", "Projects"]; for (i, n) in names.iter().enumerate() { a.exec(Cmd::SetFolderColor(vec![r.join(n)], Some(["red", "green", "purple", "orange"][i].to_string()))); } a.cfg.show_hidden = false; }),
    ("17g-newfolder-dialog", |a| { let r = root(a); a.exec(Cmd::SetView(ViewMode::Details)); a.open_prompt("New folder", "Folder name", "New Folder".into(), PromptKind::NewFolder(r), false); }),
    ("18a-go-root", |a| { a.rename = None; a.exec(Cmd::SetView(ViewMode::Details)); let r = root(a); a.exec(Cmd::Go(r)); }),
    ("18b-entry-menu", |a| { a.dialog = None; a.tab().select_only(2); a.debug_menu = 1; }),
    ("18c-bg-menu", |a| { a.debug_menu = 2; }),
    ("19-disk-usage", |a| { a.debug_menu = 0; let r = root(a); a.exec(Cmd::Go(r.clone())); a.exec(Cmd::DiskUsage(r)); }),
    ("20-go", |a| { a.dialog = None; let r = root(a); a.exec(Cmd::Go(r.join("Photos"))); }),
    ("21-quicklook-open", |a| { a.tab().select_only(2); let p = a.tab().selection(); if let Some(p) = p.first() { a.open_ql(p.clone()); } }),
    ("22-office", |a| { a.ql = None; let r = root(a); let d = r.join("_office"); let _ = std::fs::create_dir_all(&d); for n in ["a.docx", "b.xlsx", "c.pptx", "d.odt"] { let _ = std::fs::write(d.join(n), b""); } a.exec(Cmd::Go(d)); a.exec(Cmd::SetView(ViewMode::Grid)); a.reload_all(); }),
    ("23-recent", |a| { a.cfg.recent_files.insert(0, "/etc/hostname".into()); a.exec(Cmd::Go(PathBuf::from(crate::recent::FILES))); }),
    ("24-photos", |a| { let r = root(a); let _ = std::fs::remove_dir_all(r.join("_office")); a.dialog = None; a.cfg.preview_pane = false; a.exec(Cmd::Go(r)); a.exec(Cmd::SetView(ViewMode::Photos)); }),
    ("32-pathbar-edit", |a| { let r = root(a); a.exec(Cmd::Go(r.clone())); let t = a.tab(); t.edit_path = Some(r.to_string_lossy().into_owned()); t.focus_path = true; }),
    ("25-docx-preview", |a| { let r = root(a); a.dialog = None; a.exec(Cmd::Go(r.clone())); a.exec(Cmd::SetView(ViewMode::Details)); a.cfg.preview_pane = true; let t = a.tab(); t.filter.clear(); if let Some(vi) = t.view.iter().position(|&k| t.entries[k].name == "report.docx") { t.select_only(vi); } }),
    ("26-pptx-quicklook", |a| { let t = a.tab(); if let Some(vi) = t.view.iter().position(|&k| t.entries[k].name == "deck.pptx") { t.select_only(vi); } a.exec(Cmd::QuickLook); }),
    ("27-xlsx-preview", |a| { a.ql = None; let t = a.tab(); if let Some(vi) = t.view.iter().position(|&k| t.entries[k].name == "budget.xlsx") { t.select_only(vi); } }),
    ("28-rtl-list", |a| { a.ql = None; a.cfg.preview_pane = false; let r = root(a); a.exec(Cmd::Go(r)); a.exec(Cmd::SetView(ViewMode::Details)); }),
    ("29-rtl-grid", |a| { a.exec(Cmd::SetView(ViewMode::Grid)); }),
    ("30-rtl-rename", |a| { a.exec(Cmd::SetView(ViewMode::Details)); let r = root(a); a.exec(Cmd::Rename(r.join("مرحبا بالعالم.docx"))); }),
    ("31-rtl-prompt", |a| { a.rename = None; a.open_prompt("New folder", "Folder name", "שלום עולם".into(), PromptKind::NewFolder(root(a)), false); }),
    ("40-glass-details", |a| { a.dialog = None; a.rename = None; let r = root(a); a.exec(Cmd::Go(r)); a.exec(Cmd::SetView(ViewMode::Details)); a.cfg.preview_pane = true; a.cfg.glass = true; a.cfg.bg_mix = "aurora".into(); a.theme_dirty = true; let t = a.tab(); if let Some(vi) = t.view.iter().position(|&k| t.entries[k].name == "report.docx") { t.select_only(vi); } }),
    ("41-glass-grid", |a| { a.cfg.preview_pane = false; a.cfg.bg_mix = "sunset".into(); a.exec(Cmd::SetView(ViewMode::Grid)); }),
    ("42-glass-photos", |a| { a.cfg.bg_mix = "ocean".into(); let r = root(a); a.exec(Cmd::Go(r.join("Photos"))); a.exec(Cmd::SetView(ViewMode::Photos)); }),
    ("43-glass-settings", |a| { let r = root(a); a.exec(Cmd::Go(r)); a.exec(Cmd::SetView(ViewMode::Grid)); a.cfg.bg_mix = "grape".into(); a.dialog = Some(Dialog::Settings); }),
    ("44-light-glass", |a| { a.dialog = None; a.cfg.theme = "light".into(); a.cfg.bg_mix = "ocean".into(); a.theme_dirty = true; }),
    ("45-custom-mix", |a| { a.cfg.theme = "dark".into(); a.cfg.bg_mix = "custom".into(); a.cfg.accent = [20, 170, 190]; a.theme_dirty = true; a.exec(Cmd::SetView(ViewMode::Details)); }),
    ("46-forest-flat", |a| { a.cfg.glass = false; a.cfg.bg_mix = "forest".into(); a.cfg.accent = [214, 158, 12]; a.theme_dirty = true; a.exec(Cmd::SetView(ViewMode::Grid)); }),
    ("50-welcome-hello", |a| { a.ql = None; a.dialog = None; let r = root(a); a.exec(Cmd::Go(r)); a.exec(Cmd::Welcome); if let Some(w) = &mut a.welcome { w.show_step(crate::welcome::Step::Hello); } }),
    ("51-welcome-you", |a| { if let Some(w) = &mut a.welcome { w.show_step(crate::welcome::Step::You); } }),
    ("52-welcome-theme", |a| { if let Some(w) = &mut a.welcome { w.show_step(crate::welcome::Step::Theme); } }),
    ("53-welcome-begin", |a| { if let Some(w) = &mut a.welcome { w.show_step(crate::welcome::Step::Begin); } }),
    ("54-tour-1", |a| { a.show_sidebar = true; if let Some(w) = &mut a.welcome { w.show_step(crate::welcome::Step::Tour(0)); } }),
    ("55-tour-2", |a| { if let Some(w) = &mut a.welcome { w.show_step(crate::welcome::Step::Tour(1)); } }),
    ("56-tour-3", |a| { if let Some(w) = &mut a.welcome { w.show_step(crate::welcome::Step::Tour(2)); } }),
    ("57-tour-4", |a| { if let Some(w) = &mut a.welcome { w.show_step(crate::welcome::Step::Tour(3)); } }),
    ("58-tour-5", |a| { if let Some(w) = &mut a.welcome { w.show_step(crate::welcome::Step::Tour(4)); } }),
    ("47-glass-quicklook", |a| { a.cfg.glass = true; a.cfg.bg_mix = "aurora".into(); a.cfg.accent = [255, 106, 26]; a.theme_dirty = true; a.exec(Cmd::SetView(ViewMode::Details)); let t = a.tab(); if let Some(vi) = t.view.iter().position(|&k| t.entries[k].name == "deck.pptx") { t.select_only(vi); } a.exec(Cmd::QuickLook); }),
];

impl App {
    fn drive_shots(&mut self, ctx: &Context) {
        let Some(s) = &mut self.shots else { return };
        ctx.request_repaint();
        if s.asked && s.done.load(Relaxed) {
            s.step += 1; s.wait = 0; s.asked = false; s.done.store(false, Relaxed);
            if s.step >= STEPS.len() { std::process::exit(0); }
            let f = STEPS[s.step].1;
            f(self);
            return;
        }
        s.wait += 1;
        if s.wait > 45 && !s.asked {
            s.asked = true;
            let (dir, name, done, c2) = (s.dir.clone(), STEPS[s.step].0, s.done.clone(), ctx.clone());
            ctx.request_screenshot(move |image| {
                let (w, h) = (image.width() as u32, image.height() as u32);
                let buf: Vec<u8> = image.pixels().iter().flat_map(|c| c.to_array()).collect();
                if let Some(img) = image::RgbaImage::from_raw(w, h, buf) { let _ = std::fs::create_dir_all(&dir); let _ = img.save(dir.join(format!("{name}.png"))); }
                done.store(true, Relaxed);
                c2.request_repaint();
            });
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        crate::dnd_out::frame_tick();
        if !self.dnd_tried { self.dnd_tried = true; self.dnd = crate::dnd_out::DndOut::new(frame, self.notify.clone()); }
        // dragging files and leaving the window: hand the drag to the compositor so other apps can receive it
        if let Some(p) = egui::DragAndDrop::payload::<DragPaths>(&ctx) {
            let force = ctx.input(|i| (i.modifiers.shift || i.modifiers.alt) && i.pointer.is_decidedly_dragging());
            let inside = !force && ctx.pointer_latest_pos().map(|pos| ctx.content_rect().contains(pos)).unwrap_or(false);
            if !inside && !self.drag_out_started {
                if let Some(d) = &self.dnd { if d.start(&p.0) { self.drag_out_started = true; egui::DragAndDrop::clear_payload(&ctx); } }
            }
        } else if self.dnd.as_ref().map(|d| !d.busy()).unwrap_or(true) { self.drag_out_started = false; }
        if std::env::var_os("RI_FPS").is_some() {
            // dev aid: frames per second and why the last frame was requested
            use std::sync::atomic::{AtomicU32, Ordering::Relaxed as R};
            static FRAMES: AtomicU32 = AtomicU32::new(0);
            static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
            FRAMES.fetch_add(1, R);
            let mut l = LAST.lock().unwrap();
            let t0 = l.get_or_insert_with(Instant::now);
            if t0.elapsed() >= Duration::from_secs(1) { eprintln!("fps={} causes={:?}", FRAMES.swap(0, R), ctx.repaint_causes().iter().take(4).map(|c| c.to_string()).collect::<Vec<_>>()); *l = Some(Instant::now()); }
        }
        self.folder_peek.begin_frame();
        self.drive_shots(&ctx);
        crate::demo::drive(self, &ctx);
        self.drive_selftest(&ctx);
        self.poll(&ctx);
        if self.welcome.is_none() { self.keys(&ctx); }
        crate::chrome::layout(self, ui);
        self.show_dialog(&ctx);
        crate::chrome::overlays(self, &ctx);
        crate::welcome::show(self, &ctx);
        let cmds = std::mem::take(&mut self.cmds);
        for c in cmds { self.exec(c); }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(q) = &mut self.selftest_input { raw.events.append(q); }
        // during the welcome, Tab must not move focus to the buttons hidden underneath, and dropped files are ignored
        if self.welcome.is_some() {
            raw.events.retain(|e| !matches!(e, egui::Event::Key { key: Key::Tab, .. }));
            raw.dropped_files.clear();
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] { [0.0, 0.0, 0.0, 0.0] }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) { self.save_cfg(); }
}
