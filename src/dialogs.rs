// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Modal dialogs, command palette, quick look and batch rename logic.
use crate::{
    app::App,
    fsx,
    icons::{self, Ic},
    jobs::ImgFmt,
    model::*,
};
use crate::theme::Semi;
use eframe::egui::{self, vec2, Align2, Color32, Context, Key, RichText, Ui};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::Receiver,
        Arc,
    },
};

#[derive(Clone)]
pub enum ConfirmAct { Delete(Vec<PathBuf>), Trash(Vec<PathBuf>), EmptyTrash, DeleteTrash(Vec<PathBuf>) }

pub struct PropsState {
    pub paths: Vec<PathBuf>,
    pub bytes: u64, pub files: u64, pub dirs: u64,
    pub rx: Option<Receiver<(u64, u64, u64)>>,
    pub cancel: Arc<AtomicBool>,
    pub mime: String,
    pub mime_rx: Option<Receiver<String>>,
    pub mode: u32,
    pub orig_mode: u32,
    pub meta: Option<std::fs::Metadata>,
    pub link: Option<PathBuf>,
    pub hash_rx: Option<Receiver<(String, String)>>,
    pub sha: String, pub md5: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BMode { Replace, Regex, Number, Case, Extension, Insert }

pub struct BatchState {
    pub paths: Vec<PathBuf>,
    pub mode: BMode,
    pub find: String, pub replace: String,
    pub start: u32, pub pad: u32, pub base: String,
    pub case: u8,
    pub ext: String,
    pub text: String, pub at_end: bool, pub pos: u32,
    pub keep_ext: bool,
}

impl BatchState {
    pub fn new(paths: Vec<PathBuf>) -> Self {
        BatchState { paths, mode: BMode::Replace, find: String::new(), replace: String::new(), start: 1, pad: 2, base: "File".into(), case: 0, ext: String::new(), text: String::new(), at_end: false, pos: 0, keep_ext: true }
    }
    fn split(name: &str) -> (&str, &str) {
        match name.rfind('.') { Some(i) if i > 0 => (&name[..i], &name[i..]), _ => (name, "") }
    }
    pub fn compute(&self) -> Vec<(PathBuf, String)> {
        let re = if self.mode == BMode::Regex { regex::Regex::new(&self.find).ok() } else { None };
        self.paths.iter().enumerate().map(|(i, p)| {
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let (stem, ext) = if self.keep_ext { Self::split(&name) } else { (name.as_str(), "") };
            let new_stem: String = match self.mode {
                BMode::Replace => if self.find.is_empty() { stem.to_string() } else { stem.replace(&self.find, &self.replace) },
                BMode::Regex => match &re { Some(r) if !self.find.is_empty() => r.replace_all(stem, self.replace.as_str()).into_owned(), _ => stem.to_string() },
                BMode::Number => format!("{}{:0width$}", self.base, self.start as usize + i, width = self.pad as usize),
                BMode::Case => match self.case {
                    0 => stem.to_lowercase(), 1 => stem.to_uppercase(),
                    2 => stem.split(' ').map(|w| { let mut c = w.chars(); c.next().map(|f| f.to_uppercase().collect::<String>() + &c.as_str().to_lowercase()).unwrap_or_default() }).collect::<Vec<_>>().join(" "),
                    _ => stem.replace(' ', "_"),
                },
                BMode::Extension => stem.to_string(),
                BMode::Insert => { let chars: Vec<char> = stem.chars().collect(); let at = if self.at_end { chars.len() } else { (self.pos as usize).min(chars.len()) }; let mut s: String = chars[..at].iter().collect(); s.push_str(&self.text); s.extend(chars[at..].iter()); s }
            };
            let ext_out = if self.mode == BMode::Extension { if self.ext.is_empty() { String::new() } else { format!(".{}", self.ext.trim_start_matches('.')) } } else { ext.to_string() };
            (p.clone(), format!("{new_stem}{ext_out}"))
        }).collect()
    }
}

pub struct ConvertState { pub paths: Vec<PathBuf>, pub fmt: ImgFmt, pub quality: u8, pub max_dim: String }

pub enum Dialog {
    Prompt { title: String, label: String, value: String, kind: PromptKind, first: bool, stem_only: bool, color: Option<String> },
    Confirm { title: String, msg: String, act: ConfirmAct },
    Conflict { sources: Vec<PathBuf>, dest: PathBuf, mv: bool, names: Vec<String> },
    Props(Box<PropsState>),
    Batch(Box<BatchState>),
    Convert(ConvertState),
    Compress { paths: Vec<PathBuf>, name: String, fmt: crate::archive::Format },
    ExtractTo { archives: Vec<PathBuf>, dest: String },
    Connect { uri: String, user: String, pass: String, busy: Option<Receiver<Result<(), String>>>, err: String },
    Search { text: String, content: bool, regex: bool, category: String, recursive: bool },
    Palette { query: String, sel: usize },
    Settings,
    DiskUsage { dir: PathBuf, rx: Receiver<(String, u64, bool)>, items: Vec<(String, u64, bool)>, running: bool, cancel: Arc<AtomicBool> },
    FreeUpSpace(Box<crate::extras::CleanState>),
    AddBookmark { title: String, url: String, collection: String },
    Shortcuts,
    About,
    AppPicker { paths: Vec<PathBuf>, query: String, apps: Vec<crate::apps::App>, sel: Option<usize>, always: bool },
}

pub fn props_state(paths: Vec<PathBuf>, notify: &crate::jobs::Notify) -> PropsState {
    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = std::sync::mpsc::channel();
    let (p2, c2, n2) = (paths.clone(), cancel.clone(), notify.clone());
    std::thread::spawn(move || {
        let (mut b, mut f, mut d) = (0u64, 0u64, 0u64);
        for p in &p2 {
            match std::fs::symlink_metadata(p) {
                Ok(m) if m.is_dir() => { let (x, y, z) = fsx::dir_size(p, &c2); b += x; f += y; d += z + 1; }
                Ok(m) => { b += m.len(); f += 1; }
                _ => {}
            }
        }
        let _ = tx.send((b, f, d)); n2();
    });
    let (mtx, mrx) = std::sync::mpsc::channel();
    let (p3, n3) = (paths.first().cloned(), notify.clone());
    std::thread::spawn(move || { if let Some(p) = p3 { let _ = mtx.send(if p.is_dir() { "inode/directory".into() } else { crate::apps::mime_of(&p) }); n3(); } });
    let meta = paths.first().and_then(|p| std::fs::metadata(p).ok());
    let mode = meta.as_ref().map(|m| crate::sys::meta_mode(m) & 0o7777).unwrap_or(0);
    let link = paths.first().and_then(|p| std::fs::read_link(p).ok());
    PropsState { paths, bytes: 0, files: 0, dirs: 0, rx: Some(rx), cancel, mime: String::new(), mime_rx: Some(mrx), mode, orig_mode: mode, meta, link, hash_rx: None, sha: String::new(), md5: String::new() }
}

// ---------- helpers ----------
fn backdrop(ctx: &Context, alpha: u8) -> bool {
    let mut clicked = false;
    egui::Area::new(egui::Id::new("backdrop")).order(egui::Order::Middle).fixed_pos(egui::pos2(0.0, 0.0)).show(ctx, |ui| {
        let r = ctx.content_rect();
        let resp = ui.allocate_rect(r, egui::Sense::click_and_drag());
        ui.painter().rect_filled(r, 0.0, Color32::from_black_alpha(alpha));
        clicked = resp.clicked();
    });
    clicked
}

/// A borderless dialog card: heading, no title-bar line, soft shadow.
/// (SHA-256, MD5) of a file through the system tools: `sha256sum`/`md5sum`, or `certutil -hashfile` on Windows.
fn checksums(p: &std::path::Path) -> (String, String) {
    #[cfg(unix)]
    {
        let run = |c: &str| std::process::Command::new(c).arg(p).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).split_whitespace().next().unwrap_or("").to_string()).unwrap_or_default();
        (run("sha256sum"), run("md5sum"))
    }
    #[cfg(windows)]
    {
        // certutil prints a header line, the hash (sometimes space separated), then a status line
        let run = |alg: &str| std::process::Command::new("certutil").arg("-hashfile").arg(p).arg(alg).output().ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).lines().nth(1).map(|l| l.split_whitespace().collect::<String>())).unwrap_or_default();
        (run("SHA256"), run("MD5"))
    }
}

fn dlg(ctx: &Context, pal: crate::theme::Pal, title: &str, w: f32, body: impl FnOnce(&mut Ui)) {
    let mut fr = egui::Frame::window(&ctx.global_style()).inner_margin(egui::Margin::same(20)).corner_radius(14);
    if pal.glass { fr = fr.fill(Color32::TRANSPARENT); }
    egui::Window::new(title.to_string()).title_bar(false).frame(fr).collapsible(false).resizable(false).anchor(Align2::CENTER_CENTER, [0.0, -30.0]).default_width(w).min_width(w).order(egui::Order::Foreground).show(ctx, |ui| {
        // the pane is sized from its content, so its place under it is reserved first
        let under = ui.painter().add(egui::Shape::Noop);
        ui.label(RichText::new(title).semi().size(18.0));
        ui.add_space(10.0);
        body(ui);
        if pal.glass {
            let r = ui.min_rect().expand(20.0);
            ui.painter().with_clip_rect(r).set(under, crate::glass::shape(r, 14.0, &pal, pal.card.gamma_multiply(0.80)));
        }
    });
}

fn ok_only(ui: &mut Ui, label: &str, accent: Color32) -> bool {
    let mut ok = false;
    ui.add_space(8.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| { if ui.add(egui::Button::new(RichText::new(label).color(crate::theme::on(accent)).semi()).fill(accent).min_size(vec2(88.0, 28.0))).clicked() { ok = true; } });
    ok
}

fn buttons(ui: &mut Ui, ok: &str, accent: Color32) -> (bool, bool) {
    let (mut o, mut c) = (false, false);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new(RichText::new(ok).color(crate::theme::on(accent)).semi()).fill(accent).min_size(vec2(88.0, 28.0))).clicked() { o = true; }
            if ui.add(egui::Button::new("Cancel").min_size(vec2(80.0, 28.0))).clicked() { c = true; }
        });
    });
    (o, c)
}

fn esc(ctx: &Context) -> bool { ctx.input(|i| i.key_pressed(Key::Escape)) }
fn enter(ctx: &Context) -> bool { ctx.input(|i| i.key_pressed(Key::Enter)) }

fn num_text(ui: &mut Ui, v: &mut u32, w: f32) { let mut s = v.to_string(); if ui.add(egui::TextEdit::singleline(&mut s).desired_width(w)).changed() { *v = s.parse().unwrap_or(0); } }

impl App {
    pub fn open_prompt(&mut self, title: &str, label: &str, value: String, kind: PromptKind, stem_only: bool) {
        self.dialog = Some(Dialog::Prompt { title: title.into(), label: label.into(), value, kind, first: true, stem_only, color: None });
    }

    pub fn show_dialog(&mut self, ctx: &Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let accent = self.pal.accent;
        let mut keep = true;
        let mut after: Option<Box<dyn FnOnce(&mut App)>> = None;
        if !matches!(d, Dialog::Palette { .. }) { if backdrop(ctx, 110) && matches!(d, Dialog::Shortcuts | Dialog::About) { keep = false; } }
        match &mut d {
            Dialog::Prompt { title, label, value, kind, first, stem_only, color } => {
                let (mut ok, mut cancel) = (false, false);
                dlg(ctx, self.pal, title, 380.0, |ui| {
                    ui.label(label.as_str());
                    let pid = ui.make_persistent_id("prompt-field");
                    let o = crate::rtl::EditOpts::new(ui, f32::INFINITY);
                    let out = crate::rtl::edit(ui, pid, value, &o);
                    if *first {
                        out.response.request_focus();
                        let n = if *stem_only { value.rfind('.').filter(|&i| i > 0).map(|dot| value[..dot].chars().count()).unwrap_or_else(|| value.chars().count()) } else { value.chars().count() };
                        crate::rtl::select_range(ctx, pid, 0, n);
                        *first = false;
                    }
                    if matches!(kind, PromptKind::NewFolder(_)) {
                        ui.add_space(8.0);
                        ui.label(RichText::new("Folder color").color(self.pal.muted).size(12.5));
                        let ids: Vec<&str> = if self.icons.available() && !self.icons.colors.is_empty() { self.icons.colors.clone() } else { crate::themeicons::COLORS.iter().map(|c| c.0).collect() };
                        if let Some(p) = crate::views::color_swatches(ui, &ids, color.as_deref(), &self.pal) { *color = p; }
                    }
                    let (o, c) = buttons(ui, "OK", accent);
                    ok = o; cancel = c;
                });
                if enter(ctx) { ok = true; }
                if esc(ctx) { cancel = true; }
                if ok { let (k, v, col) = (kind.clone(), value.clone(), color.clone()); keep = false; after = Some(Box::new(move |a| { a.new_folder_color = col; a.prompt_done(k, v); })); }
                if cancel { keep = false; }
            }
            Dialog::Confirm { title, msg, act } => {
                let (mut ok, mut cancel) = (false, false);
                dlg(ctx, self.pal, title, 400.0, |ui| { ui.label(msg.as_str()); let (o, c) = buttons(ui, "Yes", Color32::from_rgb(210, 70, 60)); ok = o; cancel = c; });
                if enter(ctx) { ok = true; }
                if esc(ctx) { cancel = true; }
                if ok { let a = act.clone(); after = Some(Box::new(move |app| app.confirmed(a))); keep = false; }
                if cancel { keep = false; }
            }
            Dialog::Conflict { sources, dest, mv, names } => {
                let mut choice: Option<crate::jobs::Conflict> = None;
                let mut cancel = false;
                dlg(ctx, self.pal, "Items already exist", 440.0, |ui| {
                    ui.label(format!("{} item(s) in the destination already have the same name:", names.len()));
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical().max_height(120.0).show(ui, |ui| { for n in names.iter().take(50) { ui.label(RichText::new(n.as_str()).color(self.pal.muted)); } });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(egui::Button::new("Keep both").min_size(vec2(110.0, 30.0))).clicked() { choice = Some(crate::jobs::Conflict::Rename); }
                        if ui.add(egui::Button::new("Replace").min_size(vec2(100.0, 30.0))).clicked() { choice = Some(crate::jobs::Conflict::Overwrite); }
                        if ui.add(egui::Button::new("Skip").min_size(vec2(90.0, 30.0))).clicked() { choice = Some(crate::jobs::Conflict::Skip); }
                        if ui.add(egui::Button::new("Cancel").min_size(vec2(80.0, 30.0))).clicked() { cancel = true; }
                    });
                });
                if esc(ctx) { cancel = true; }
                if let Some(c) = choice { let (s, de, m) = (sources.clone(), dest.clone(), *mv); after = Some(Box::new(move |a| a.run_transfer(s, de, m, c))); keep = false; }
                if cancel { keep = false; }
            }
            Dialog::Props(st) => { if !self.props_ui(ctx, st) { keep = false; } }
            Dialog::Batch(st) => {
                let mut res = 0;
                dlg(ctx, self.pal, "Batch rename", 620.0, |ui| res = batch_ui(ui, st, accent, self.pal.muted));
                if esc(ctx) { res = 2; }
                if res == 1 { let pairs: Vec<_> = st.compute().into_iter().map(|(p, n)| (p.clone(), p.with_file_name(n))).collect(); after = Some(Box::new(move |a| a.do_rename(pairs))); keep = false; }
                if res == 2 { keep = false; }
            }
            Dialog::Convert(st) => {
                let (mut ok, mut cancel) = (false, false);
                dlg(ctx, self.pal, "Convert images", 380.0, |ui| {
                    ui.label(format!("{} image(s)", st.paths.len()));
                    ui.horizontal(|ui| { ui.label("Format"); for (f, n) in [(ImgFmt::Png, "PNG"), (ImgFmt::Jpeg, "JPEG"), (ImgFmt::Webp, "WebP"), (ImgFmt::Bmp, "BMP"), (ImgFmt::Gif, "GIF")] { ui.selectable_value(&mut st.fmt, f, n); } });
                    if st.fmt == ImgFmt::Jpeg { ui.horizontal(|ui| { ui.label("Quality"); let mut q = st.quality as u32; ui.add(egui::Slider::new(&mut q, 1..=100)); st.quality = q as u8; }); }
                    ui.horizontal(|ui| { ui.label("Max size (px, 0 = keep)"); ui.add(egui::TextEdit::singleline(&mut st.max_dim).desired_width(70.0)); });
                    let (o, c) = buttons(ui, "Convert", accent); ok = o; cancel = c;
                });
                if esc(ctx) { cancel = true; }
                if ok { let (p, f, q, m) = (st.paths.clone(), st.fmt, st.quality, st.max_dim.parse().unwrap_or(0)); after = Some(Box::new(move |a| a.start_convert(p, f, q, m))); keep = false; }
                if cancel { keep = false; }
            }
            Dialog::Compress { paths, name, fmt } => {
                let (mut ok, mut cancel) = (false, false);
                dlg(ctx, self.pal, "Compress", 400.0, |ui| {
                    ui.label(format!("{} item(s)", paths.len()));
                    ui.horizontal(|ui| { for (f, n) in [(crate::archive::Format::Zip, "ZIP"), (crate::archive::Format::TarGz, "tar.gz"), (crate::archive::Format::SevenZ, "7z")] { ui.selectable_value(fmt, f, n); } });
                    ui.horizontal(|ui| { ui.add(egui::TextEdit::singleline(name).desired_width(240.0)); ui.label(format!(".{}", fmt.ext())); });
                    let (o, c) = buttons(ui, "Compress", accent); ok = o; cancel = c;
                });
                if enter(ctx) { ok = true; }
                if esc(ctx) { cancel = true; }
                if ok { let (p, n, f) = (paths.clone(), name.clone(), *fmt); after = Some(Box::new(move |a| a.start_compress(p, n, f))); keep = false; }
                if cancel { keep = false; }
            }
            Dialog::ExtractTo { archives, dest } => {
                let (mut ok, mut cancel) = (false, false);
                dlg(ctx, self.pal, "Extract to", 460.0, |ui| { ui.label("Destination folder"); ui.add(egui::TextEdit::singleline(dest).desired_width(f32::INFINITY)); let (o, c) = buttons(ui, "Extract", accent); ok = o; cancel = c; });
                if enter(ctx) { ok = true; }
                if esc(ctx) { cancel = true; }
                if ok { let (a2, d2) = (archives.clone(), PathBuf::from(dest.clone())); after = Some(Box::new(move |a| a.start_extract(a2, Some(d2)))); keep = false; }
                if cancel { keep = false; }
            }
            Dialog::Connect { uri, user, pass, busy, err } => {
                let (mut ok, mut cancel) = (false, false);
                let is_busy = busy.is_some();
                dlg(ctx, self.pal, "Connect to server", 420.0, |ui| {
                    ui.label("Address (sftp://host, smb://host/share, ftp://host, dav://host …)");
                    ui.add(egui::TextEdit::singleline(uri).desired_width(f32::INFINITY).hint_text("sftp://example.com/"));
                    ui.horizontal(|ui| { ui.label("User"); ui.add(egui::TextEdit::singleline(user).desired_width(140.0)); ui.label("Password"); ui.add(egui::TextEdit::singleline(pass).password(true).desired_width(140.0)); });
                    if !err.is_empty() { ui.colored_label(Color32::from_rgb(235, 90, 90), err.as_str()); }
                    if is_busy { ui.horizontal(|ui| { ui.spinner(); ui.label("Connecting…"); }); }
                    let (o, c) = buttons(ui, "Connect", accent); ok = o && !is_busy; cancel = c;
                });
                if let Some(rx) = busy { if let Ok(r) = rx.try_recv() { match r { Ok(()) => { let u = uri.clone(); after = Some(Box::new(move |a| a.connected(u))); keep = false; } Err(e) => { *err = e; *busy = None; } } } }
                if esc(ctx) { cancel = true; }
                if ok && !uri.trim().is_empty() {
                    let (u, us, pw, n) = (uri.trim().to_string(), user.clone(), pass.clone(), self.notify.clone());
                    let (tx, rx) = std::sync::mpsc::channel();
                    std::thread::spawn(move || { let _ = tx.send(crate::drives::connect(&u, &us, &pw)); n(); });
                    *busy = Some(rx); err.clear();
                }
                if cancel { keep = false; }
            }
            Dialog::Search { text, content, regex, category, recursive } => {
                let (mut ok, mut cancel) = (false, false);
                dlg(ctx, self.pal, "Search", 460.0, |ui| {
                    ui.label("Search by name, content, or category. Use * and ? as wildcards.");
                    let r = crate::rtl::field(ui, "search-field", text, f32::INFINITY, "name, *.jpg, or leave empty for category");
                    if !r.has_focus() && text.is_empty() && category.is_empty() { r.request_focus(); }
                    ui.add_space(6.0);
                    ui.label(RichText::new("Category").size(12.0).color(self.pal.muted));
                    ui.horizontal_wrapped(|ui| {
                        for (k, label) in crate::search::CATEGORIES {
                            let active = category == k;
                            if ui.selectable_label(active, *label).clicked() { *category = (*k).to_string(); }
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.checkbox(recursive, "Include subfolders");
                        ui.checkbox(content, "Search inside text files");
                        ui.checkbox(regex, "Regex");
                    });
                    let (o, c) = buttons(ui, "Search", accent); ok = o; cancel = c;
                });
                if enter(ctx) { ok = true; }
                if esc(ctx) { cancel = true; }
                if ok { let (t, c, r, cat, rec) = (text.clone(), *content, *regex, category.clone(), *recursive); after = Some(Box::new(move |a| a.run_search_ext(t, c, r, cat, rec))); keep = false; }
                if cancel { keep = false; }
            }
            Dialog::FreeUpSpace(st) => {
                let mut close = false;
                let pal = self.pal;
                let mut sink = Vec::new();
                dlg(ctx, pal, "Free Up Space", 560.0, |ui| {
                    close = crate::extras::clean_ui(st, ui, &pal, &mut sink);
                });
                if esc(ctx) { st.cancel.store(true, Relaxed); close = true; }
                if !sink.is_empty() { after = Some(Box::new(move |a| a.cmds.extend(sink))); }
                if close { keep = false; }
            }
            Dialog::AddBookmark { title, url, collection } => {
                let (mut ok, mut cancel) = (false, false);
                dlg(ctx, self.pal, "Add web bookmark", 420.0, |ui| {
                    ui.label("Title");
                    ui.add(egui::TextEdit::singleline(title).desired_width(f32::INFINITY).hint_text("My site"));
                    ui.label("URL");
                    ui.add(egui::TextEdit::singleline(url).desired_width(f32::INFINITY).hint_text("https://example.com"));
                    ui.label("Collection");
                    ui.add(egui::TextEdit::singleline(collection).desired_width(f32::INFINITY).hint_text("Links"));
                    let (o, c) = buttons(ui, "Add", accent); ok = o; cancel = c;
                });
                if enter(ctx) { ok = true; }
                if esc(ctx) { cancel = true; }
                if ok && !url.trim().is_empty() {
                    let bm = crate::config::WebBookmark {
                        title: if title.trim().is_empty() { url.trim().to_string() } else { title.trim().to_string() },
                        url: if url.contains("://") { url.trim().to_string() } else { format!("https://{}", url.trim()) },
                        collection: if collection.trim().is_empty() { "Links".into() } else { collection.trim().to_string() },
                    };
                    after = Some(Box::new(move |a| { a.cfg.web_bookmarks.push(bm); a.cfg_dirty = true; a.toast("Bookmark added", false); }));
                    keep = false;
                }
                if cancel { keep = false; }
            }
            Dialog::Palette { query, sel } => { if let Some(c) = self.palette_ui(ctx, query, sel) { match c { PaletteResult::Close => keep = false, PaletteResult::Run(cmds) => { keep = false; after = Some(Box::new(move |a| a.cmds.extend(cmds))); } } } }
            Dialog::AppPicker { paths, query, apps, sel, always } => {
                let (mut ok, mut cancel) = (false, false);
                let pal = self.pal;
                let q = query.to_lowercase();
                let shown: Vec<usize> = (0..apps.len()).filter(|&i| q.is_empty() || apps[i].name.to_lowercase().contains(&q)).collect();
                let mut dbl = None;
                dlg(ctx, self.pal, "Open with", 420.0, |ui| {
                    let what = if paths.len() == 1 { paths[0].file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() } else { format!("{} files", paths.len()) };
                    ui.label(RichText::new(what).color(pal.muted));
                    let r = ui.add(egui::TextEdit::singleline(query).desired_width(f32::INFINITY).hint_text("Search applications"));
                    if !r.has_focus() && query.is_empty() { r.request_focus(); }
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for &i in &shown {
                            let a = &apps[i];
                            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), egui::Sense::click());
                            if *sel == Some(i) { ui.painter().rect_filled(rect, 6.0, pal.accent.gamma_multiply(0.35)); } else if resp.hovered() { ui.painter().rect_filled(rect, 6.0, pal.hover); }
                            let ir = egui::Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), vec2(22.0, 22.0));
                            if let Some(t) = self.icons.app_icon(ctx, &a.icon, 22.0) { ui.painter().image(t.id(), ir, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE); }
                            ui.painter().text(rect.left_center() + vec2(40.0, 0.0), Align2::LEFT_CENTER, &a.name, egui::FontId::proportional(13.5), pal.text);
                            if resp.clicked() { *sel = Some(i); }
                            if resp.double_clicked() { dbl = Some(i); }
                        }
                        if shown.is_empty() { ui.label("No matching applications"); }
                    });
                    ui.add_space(4.0);
                    ui.checkbox(always, "Always open this file type with the selected app");
                    let (o, c) = buttons(ui, "Open", accent); ok = o; cancel = c;
                });
                if let Some(i) = dbl { *sel = Some(i); ok = true; }
                if enter(ctx) { ok = true; }
                if esc(ctx) { cancel = true; }
                if ok {
                    if let Some(a) = sel.and_then(|i| apps.get(i)).cloned() {
                        let (ps, al) = (paths.clone(), *always);
                        after = Some(Box::new(move |app| {
                            if al { if let Some(f) = ps.first() { app.cmds.push(Cmd::SetDefaultApp(a.clone(), f.clone())); } }
                            app.cmds.push(Cmd::OpenWith(a, ps));
                        }));
                        keep = false;
                    }
                }
                if cancel { keep = false; }
            }
            Dialog::Settings => { if !self.settings_ui(ctx) { keep = false; } }
            Dialog::DiskUsage { dir, rx, items, running, cancel } => {
                while let Ok(m) = rx.try_recv() { if m.0.is_empty() { *running = false; } else { items.push(m); } }
                items.sort_by(|a, b| b.1.cmp(&a.1));
                let total: u64 = items.iter().map(|i| i.1).sum();
                let max = items.first().map(|i| i.1).unwrap_or(1).max(1);
                let (pal, mut go): (_, Option<PathBuf>) = (self.pal, None);
                let mut close = false;
                dlg(ctx, self.pal, "Disk usage", 600.0, |ui| {
                    ui.horizontal(|ui| { ui.label(RichText::new(dir.display().to_string()).color(pal.muted)); if *running { ui.spinner(); } });
                    ui.label(RichText::new(format!("{} in {} items", fsx::human_size(total), items.len())).semi());
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                        for (name, size, is_dir) in items.iter().take(300) {
                            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), egui::Sense::click());
                            if resp.hovered() { ui.painter().rect_filled(r, 6.0, pal.hover); }
                            let w = (r.width() - 190.0).max(40.0) * (*size as f32 / max as f32);
                            ui.painter().rect_filled(egui::Rect::from_min_size(r.left_top() + vec2(0.0, 3.0), vec2(w.max(2.0), 20.0)), 4.0, if *is_dir { pal.accent.gamma_multiply(0.35) } else { pal.surface });
                            ui.painter().text(r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, name, egui::FontId::proportional(13.0), pal.text);
                            let pct = if total > 0 { *size as f64 * 100.0 / total as f64 } else { 0.0 };
                            ui.painter().text(r.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, format!("{}  ·  {:.1}%", fsx::human_size(*size), pct), egui::FontId::proportional(12.5), pal.muted);
                            if resp.clicked() && *is_dir { go = Some(dir.join(name)); }
                        }
                    });
                    if ok_only(ui, "Close", accent) { close = true; }
                });
                if esc(ctx) { close = true; }
                if let Some(p) = go { after = Some(Box::new(move |a| a.cmds.push(Cmd::Go(p)))); close = true; }
                if close { cancel.store(true, Relaxed); keep = false; }
            }
            Dialog::Shortcuts => { dlg(ctx, self.pal, "Keyboard shortcuts", 520.0, |ui| { shortcuts_ui(ui, self.pal.muted); }); if esc(ctx) { keep = false; } }
            Dialog::About => {
                dlg(ctx, self.pal, "About Ri Files", 380.0, |ui| {
                    ui.label(RichText::new("Ri Files").size(22.0).semi().color(accent));
                    ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                    ui.label("A fast, light file manager for Linux. Native Rust, no web engine.");
                    ui.label(RichText::new("Made by Ri (Omar)").semi());
                    if ui.link("github.com/OmarHawash-Ri").clicked() { let _ = crate::apps::open_default(std::path::Path::new("https://github.com/OmarHawash-Ri")); }
                    ui.label(RichText::new("Free to use and to build on with credit. Ri Files License, see LICENSE.").color(self.pal.muted));
                    ui.label(RichText::new(format!("Running on {}", crate::distro::get().line())).color(self.pal.muted));
                    ui.label(RichText::new("Config: ~/.config/ri-files/config.json").color(self.pal.muted));
                    if ok_only(ui, "OK", accent) { keep = false; }
                });
                if esc(ctx) { keep = false; }
            }
        }
        if keep { self.dialog = Some(d); }
        if let Some(f) = after { f(self); }
    }

    fn props_ui(&mut self, ctx: &Context, st: &mut PropsState) -> bool {
        if st.paths.is_empty() { return false; }
        if let Some(rx) = &st.rx { if let Ok((b, f, d)) = rx.try_recv() { st.bytes = b; st.files = f; st.dirs = d; st.rx = None; } }
        if let Some(rx) = &st.mime_rx { if let Ok(m) = rx.try_recv() { st.mime = m; st.mime_rx = None; } }
        let mut open = true;
        let (muted, accent) = (self.pal.muted, self.pal.accent);
        let mut apply_mode = false;
        dlg(ctx, self.pal, "Properties", 440.0, |ui| {
            let first = st.paths[0].clone();
            let name = if st.paths.len() == 1 { first.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| first.display().to_string()) } else { format!("{} items", st.paths.len()) };
            ui.label(RichText::new(name).size(16.0).semi());
            ui.add_space(4.0);
            egui::Grid::new("props").num_columns(2).spacing([14.0, 6.0]).show(ui, |ui| {
                let row = |ui: &mut Ui, k: &str, v: String| { ui.label(RichText::new(k).color(muted)); ui.add(egui::Label::new(v).wrap()); ui.end_row(); };
                if st.paths.len() == 1 { row(ui, "Location", first.parent().map(|p| p.display().to_string()).unwrap_or_default()); }
                if !st.mime.is_empty() { row(ui, "Type", st.mime.clone()); }
                if st.paths.len() == 1 && first.is_file() {
                    if let Ok((iw, ih)) = image::image_dimensions(&first) {
                        let ext = first.extension().and_then(|s| s.to_str()).unwrap_or("").to_uppercase();
                        row(ui, "Format", format!("{iw} × {ih} px {}", ext));
                    }
                }
                let size = if st.rx.is_some() { format!("{} (calculating…)", fsx::human_size(st.bytes)) } else { format!("{} ({} bytes)", fsx::human_size(st.bytes), st.bytes) };
                row(ui, "Size", size);
                if st.dirs > 0 || st.files > 1 { row(ui, "Contains", format!("{} files, {} folders", st.files, st.dirs.saturating_sub(if st.paths.len() == 1 && st.paths[0].is_dir() { 1 } else { 0 }))); }
                if let Some(l) = &st.link { row(ui, "Link target", l.display().to_string()); }
                if let Some(m) = &st.meta {
                    for (label, t) in crate::sys::meta_times(m) { row(ui, label, fsx::format_time(t)); }
                    if let Some(o) = crate::sys::meta_owner(m) { row(ui, "Owner", o); }
                }
                if let Some(((a, t), true)) = fsx::free_space(&first).map(|x| (x, st.paths.len() == 1)) { row(ui, "Disk space", format!("{} free of {}", fsx::human_size(a), fsx::human_size(t))); }
            });
            #[cfg(unix)] // Unix mode bits; Windows has no equivalent grid
            if st.meta.is_some() && st.paths.len() == 1 {
                ui.add_space(8.0);
                ui.label(RichText::new("Permissions").color(muted));
                egui::Grid::new("perm").num_columns(4).spacing([18.0, 4.0]).show(ui, |ui| {
                    ui.label(""); ui.label("Read"); ui.label("Write"); ui.label("Execute"); ui.end_row();
                    for (who, shift) in [("Owner", 6), ("Group", 3), ("Others", 0)] {
                        ui.label(who);
                        for bit in [4u32, 2, 1] { let mut on = st.mode & (bit << shift) != 0; if ui.checkbox(&mut on, "").changed() { if on { st.mode |= bit << shift } else { st.mode &= !(bit << shift) } } }
                        ui.end_row();
                    }
                });
                ui.label(RichText::new(format!("Mode {:04o}", st.mode)).color(muted).small());
            }
            if st.paths.len() == 1 && st.meta.as_ref().map(|m| m.is_file()).unwrap_or(false) {
                ui.add_space(6.0);
                if let Some(rx) = &st.hash_rx { if let Ok((s, m)) = rx.try_recv() { st.sha = s; st.md5 = m; st.hash_rx = None; } }
                if st.sha.is_empty() {
                    if st.hash_rx.is_some() { ui.horizontal(|ui| { ui.spinner(); ui.label("Calculating checksums…"); }); }
                    else if ui.button("Calculate checksums").clicked() {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let (p, n) = (st.paths[0].clone(), self.notify.clone());
                        std::thread::spawn(move || {
                            let _ = tx.send(checksums(&p)); n();
                        });
                        st.hash_rx = Some(rx);
                    }
                } else {
                    for (k, v) in [("SHA-256", st.sha.clone()), ("MD5", st.md5.clone())] {
                        ui.horizontal(|ui| { ui.label(RichText::new(k).color(muted)); ui.add(egui::Label::new(RichText::new(&v).monospace().size(11.5)).selectable(true)); if ui.small_button("Copy").clicked() { ctx.copy_text(v.clone()); } });
                    }
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Button::new(RichText::new("Close").color(crate::theme::on(accent)).semi()).fill(accent).min_size(vec2(88.0, 28.0))).clicked() { open = false; }
                    if st.mode != st.orig_mode && ui.add(egui::Button::new("Apply permissions").min_size(vec2(130.0, 28.0))).clicked() { apply_mode = true; }
                });
            });
        });
        #[cfg(unix)]
        if apply_mode {
            use std::os::unix::fs::PermissionsExt;
            match std::fs::set_permissions(&st.paths[0], std::fs::Permissions::from_mode(st.mode)) { Ok(_) => { st.orig_mode = st.mode; self.toast("Permissions updated", false); } Err(e) => self.toast(&format!("chmod failed: {e}"), true) }
        }
        if esc(ctx) { open = false; }
        if !open { st.cancel.store(true, Relaxed); }
        open
    }

    fn settings_ui(&mut self, ctx: &Context) -> bool {
        let mut open = true;
        let mut changed = false;
        let mut theme_changed = false;
        let muted = self.pal.muted;
        let accent = self.pal.accent;
        dlg(ctx, self.pal, "Settings", 520.0, |ui| {
            egui::ScrollArea::vertical().max_height((ui.ctx().content_rect().height() - 190.0).clamp(240.0, 640.0)).show(ui, |ui| {
                ui.label(RichText::new("Theme and color").semi());
                ui.add_space(4.0);
                // four tiles with a miniature of each look
                ui.horizontal(|ui| {
                    for (key, label) in [("light", "Light"), ("dark", "Dark"), ("gray", "Dark gray"), ("system", "System")] {
                        let selected = self.cfg.theme == key;
                        let (r, resp) = ui.allocate_exact_size(vec2(92.0, 78.0), egui::Sense::click());
                        let swatch = |rect: egui::Rect, mode: u8, clip: egui::Rect| {
                            let (bg, side, card, line) = match mode {
                                1 => (Color32::from_rgb(0xF4, 0xF1, 0xEE), Color32::from_rgb(0xE2, 0xDE, 0xDA), Color32::WHITE, Color32::from_rgb(0xB8, 0xB2, 0xAC)),
                                2 => (Color32::from_rgb(0x28, 0x2B, 0x30), Color32::from_rgb(0x32, 0x36, 0x3C), Color32::from_rgb(0x1D, 0x20, 0x24), Color32::from_rgb(0x70, 0x76, 0x80)),
                                _ => (Color32::from_rgb(0x16, 0x13, 0x11), Color32::from_rgb(0x24, 0x20, 0x1D), Color32::from_rgb(0x0C, 0x0B, 0x0A), Color32::from_rgb(0x5C, 0x56, 0x50)),
                            };
                            let pr = ui.painter().with_clip_rect(clip);
                            pr.rect_filled(rect, 8.0, bg);
                            pr.rect_filled(egui::Rect::from_min_size(rect.min + vec2(5.0, 6.0), vec2(16.0, rect.height() - 12.0)), 3.0, side);
                            for k in 0..3 { pr.rect_filled(egui::Rect::from_min_size(rect.min + vec2(8.0, 10.0 + k as f32 * 8.0), vec2(10.0, 3.0)), 1.5, line); }
                            let cr = egui::Rect::from_min_max(rect.min + vec2(25.0, 6.0), rect.max - vec2(5.0, 6.0));
                            pr.rect_filled(cr, 4.0, card);
                            pr.rect_filled(egui::Rect::from_min_size(cr.min + vec2(5.0, 6.0), vec2(26.0, 3.0)), 1.5, line);
                            pr.rect_filled(egui::Rect::from_min_size(cr.min + vec2(5.0, 12.0), vec2(18.0, 3.0)), 1.5, line);
                            pr.rect_filled(egui::Rect::from_min_size(egui::pos2(cr.right() - 20.0, cr.bottom() - 11.0), vec2(15.0, 6.0)), 3.0, self.pal.accent);
                        };
                        let tile = egui::Rect::from_min_size(r.min, vec2(92.0, 56.0));
                        match key {
                            "light" => swatch(tile, 1, tile),
                            "dark" => swatch(tile, 0, tile),
                            "gray" => swatch(tile, 2, tile),
                            _ => { swatch(tile, 0, tile); swatch(tile, 1, egui::Rect::from_min_max(tile.min, egui::pos2(tile.center().x, tile.bottom()))); }
                        }
                        ui.painter().rect_stroke(tile, 8.0, egui::Stroke::new(if selected { 2.0 } else { 1.0 }, if selected { self.pal.accent } else { self.pal.press }), egui::StrokeKind::Outside);
                        ui.painter().text(egui::pos2(r.center().x, r.bottom() - 8.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(12.0), if selected { self.pal.text } else { self.pal.muted });
                        if resp.clicked() { self.cfg.theme = key.into(); theme_changed = true; }
                    }
                });
                ui.add_space(8.0);
                ui.label(RichText::new("Accent color").color(muted));
                ui.label(RichText::new("Selection, focus and buttons").size(12.0).color(self.pal.faint));
                const ACCENTS: [(&str, [u8; 3]); 7] = [("Ri orange", [255, 106, 26]), ("Blue", [33, 150, 243]), ("Periwinkle", [110, 120, 235]), ("Purple", [168, 90, 228]), ("Pink", [226, 64, 154]), ("Red", [222, 56, 60]), ("Gold", [214, 158, 12])];
                ui.horizontal(|ui| {
                    for (_, c) in ACCENTS {
                        let (r, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), egui::Sense::click());
                        ui.painter().circle_filled(r.center(), 11.0, Color32::from_rgb(c[0], c[1], c[2]));
                        if self.cfg.accent == c { ui.painter().circle_stroke(r.center(), 13.5, egui::Stroke::new(2.0, self.pal.text)); }
                        if resp.clicked() { self.cfg.accent = c; theme_changed = true; }
                    }
                });
                if let Some((name, _)) = ACCENTS.iter().find(|(_, c)| *c == self.cfg.accent) { ui.label(RichText::new(*name).size(12.0).color(self.pal.faint)); }
                if ui.horizontal(|ui| { let r = ui.color_edit_button_srgb(&mut self.cfg.accent).changed(); ui.label(RichText::new("Any other color").color(muted)); r }).inner { theme_changed = true; }
                ui.add_space(8.0);
                ui.label(RichText::new("Background mix").color(muted));
                ui.horizontal_wrapped(|ui| {
                    let custom = [self.cfg.bg_a, self.cfg.bg_b, self.cfg.bg_b];
                    for (key, label, cols) in crate::theme::MIXES.iter().map(|m| (m.0, m.1, m.2)).chain([("custom", "Custom", custom)]) {
                        let (r, resp) = ui.allocate_exact_size(vec2(58.0, 50.0), egui::Sense::click());
                        let tile = egui::Rect::from_min_size(r.min, vec2(58.0, 32.0));
                        let c = |k: [u8; 3]| Color32::from_rgb(k[0], k[1], k[2]);
                        let mut mesh = egui::Mesh::default();
                        for (p, k) in [(tile.left_top(), cols[0]), (tile.right_top(), cols[1]), (tile.right_bottom(), cols[2]), (tile.left_bottom(), cols[0])] { mesh.colored_vertex(p, c(k)); }
                        mesh.add_triangle(0, 1, 2);
                        mesh.add_triangle(0, 2, 3);
                        ui.painter().add(egui::Shape::mesh(mesh));
                        let selected = self.cfg.bg_mix == key;
                        ui.painter().rect_stroke(tile, 3.0, egui::Stroke::new(if selected { 2.0 } else { 1.0 }, if selected { self.pal.text } else { self.pal.press }), egui::StrokeKind::Outside);
                        ui.painter().text(egui::pos2(r.center().x, r.bottom() - 7.0), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(11.5), if selected { self.pal.text } else { self.pal.muted });
                        if resp.clicked() { self.cfg.bg_mix = key.into(); changed = true; }
                    }
                });
                if self.cfg.bg_mix == "custom" {
                    ui.horizontal(|ui| {
                        ui.label("From");
                        changed |= ui.color_edit_button_srgb(&mut self.cfg.bg_a).changed();
                        ui.label("to");
                        changed |= ui.color_edit_button_srgb(&mut self.cfg.bg_b).changed();
                    });
                }
                changed |= ui.checkbox(&mut self.cfg.bg_fade, "Fade slowly from one color to the next").changed();
                if self.cfg.bg_fade { ui.horizontal(|ui| { ui.label("Seconds per color"); changed |= ui.add(egui::Slider::new(&mut self.cfg.bg_fade_secs, 2.0..=30.0).step_by(1.0)).changed(); }); }
                fn percent(v: &mut f32, range: std::ops::RangeInclusive<f32>) -> egui::Slider<'_> { egui::Slider::new(v, range).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).custom_parser(|t| t.trim_end_matches('%').trim().parse::<f64>().ok().map(|v| v / 100.0)) }
                ui.horizontal(|ui| { ui.label("Window opacity"); changed |= ui.add(percent(&mut self.cfg.window_opacity, 0.4..=1.0)).changed(); });
                ui.horizontal(|ui| { ui.label("Panel opacity"); theme_changed |= ui.add(percent(&mut self.cfg.panel_opacity, 0.2..=1.0)).changed(); });
                ui.horizontal(|ui| {
                    ui.label("Background image");
                    if ui.add(egui::TextEdit::singleline(&mut self.cfg.bg_image).desired_width(220.0).hint_text("/path/to/wallpaper.jpg")).changed() {
                        self.bg_tex = None; changed = true;
                    }
                    if !self.cfg.bg_image.is_empty() && ui.small_button("Clear").clicked() { self.cfg.bg_image.clear(); self.bg_tex = None; changed = true; }
                });
                if !self.cfg.bg_image.is_empty() {
                    ui.horizontal(|ui| { ui.label("Image opacity"); changed |= ui.add(percent(&mut self.cfg.bg_image_opacity, 0.05..=1.0)).changed(); });
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Liquid glass").semi());
                theme_changed |= ui.checkbox(&mut self.cfg.glass, "Glass panels and dialogs").changed();
                if self.cfg.glass {
                    ui.horizontal(|ui| { ui.label("Frost"); theme_changed |= ui.add(percent(&mut self.cfg.glass_frost, 0.0..=1.0)).changed(); });
                    ui.horizontal(|ui| { ui.label("Edge bending"); theme_changed |= ui.add(percent(&mut self.cfg.glass_refraction, 0.0..=1.0)).changed(); });
                }
                if ui.small_button("Reset the look").clicked() {
                    let d = crate::config::Config::default();
                    let c = &mut self.cfg;
                    (c.accent, c.bg_mix, c.bg_a, c.bg_b, c.bg_fade, c.bg_fade_secs) = (d.accent, d.bg_mix, d.bg_a, d.bg_b, d.bg_fade, d.bg_fade_secs);
                    (c.window_opacity, c.panel_opacity, c.glass, c.glass_frost, c.glass_refraction) = (d.window_opacity, d.panel_opacity, d.glass, d.glass_frost, d.glass_refraction);
                    theme_changed = true;
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| { ui.label("UI scale"); if ui.add(egui::Slider::new(&mut self.cfg.ui_scale, 0.8..=1.6).step_by(0.05)).drag_stopped() { theme_changed = true; } });
                ui.horizontal(|ui| { ui.label("Grid icon size"); changed |= ui.add(egui::Slider::new(&mut self.cfg.icon_size, 48.0..=192.0)).changed(); });
                if ui.button("Show the welcome and tour again").clicked() { self.cmds.push(Cmd::Welcome); }
                ui.add_space(8.0);
                ui.label(RichText::new("Updates").semi());
                ui.horizontal(|ui| {
                    ui.label(format!("Ri Files {}", crate::update::VERSION));
                    let state = crate::update::state();
                    if ui.add_enabled(state != crate::update::State::Checking, egui::Button::new("Check for updates")).clicked() { crate::update::check(ui.ctx().clone()); }
                });
                match crate::update::state() {
                    crate::update::State::Idle => {}
                    crate::update::State::Checking => { ui.label(RichText::new("Checking…").color(muted)); }
                    crate::update::State::Latest => { ui.label(RichText::new("You have the newest version.").color(muted)); }
                    crate::update::State::Failed(why) => { ui.label(RichText::new(why).color(muted)); }
                    crate::update::State::Newer(v) => {
                        ui.horizontal(|ui| {
                            ui.label(format!("Version {v} is out."));
                            if ui.button("Open the download page").clicked() { let _ = crate::apps::open_default(std::path::Path::new(crate::update::PAGE)); }
                        });
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Layout").semi());
                ui.label(RichText::new("Details columns").color(muted));
                ui.horizontal_wrapped(|ui| {
                    for (key, label) in [("col-modified", "Date modified"), ("col-type", "Type"), ("col-size", "Size")] {
                        let mut on = !self.cfg.hidden_ui.iter().any(|h| h == key);
                        if ui.checkbox(&mut on, label).changed() { self.cfg.hidden_ui.retain(|k| k != key); if !on { self.cfg.hidden_ui.push(key.into()); } changed = true; }
                    }
                });
                ui.label(RichText::new("Untick what you do not use; it disappears right away.").color(muted));
                for (title, items) in [
                    ("Toolbar", &[("new", "New"), ("cut", "Cut"), ("copy", "Copy"), ("paste", "Paste"), ("rename", "Rename"), ("trash", "Trash"), ("more", "More"), ("sort", "Sort"), ("view", "View"), ("split", "Split view"), ("preview", "Preview pane")][..]),
                    ("Sidebar", &[("recent", "Recent"), ("pinned", "Favorites"), ("drives", "Drives"), ("bookmarks", "Web bookmarks"), ("network", "Network"), ("cloud", "Cloud"), ("tags", "Tags"), ("trash", "Trash")][..]),
                ] {
                    ui.label(RichText::new(title).color(muted));
                    ui.horizontal_wrapped(|ui| {
                        for (id, label) in items {
                            let key = if title == "Sidebar" { format!("side-{id}") } else { (*id).to_string() };
                            let mut on = !self.cfg.hidden_ui.contains(&key);
                            if ui.checkbox(&mut on, *label).changed() {
                                self.cfg.hidden_ui.retain(|k| k != &key);
                                if !on { self.cfg.hidden_ui.push(key); }
                                changed = true;
                            }
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Sidebar density").color(muted));
                    for (k, l) in [("compact", "Compact"), ("normal", "Normal"), ("comfortable", "Comfortable")] {
                        if ui.selectable_label(self.cfg.sidebar_density == k, l).clicked() { self.cfg.sidebar_density = k.into(); changed = true; }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Sidebar order").color(muted));
                    let mut swap: Option<(usize, usize)> = None;
                    for i in 0..self.cfg.sidebar_order.len() {
                        let name = self.cfg.sidebar_order[i].clone();
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            if i > 0 && ui.small_button("←").clicked() { swap = Some((i, i - 1)); }
                            ui.label(RichText::new(name).size(11.5));
                            if i + 1 < self.cfg.sidebar_order.len() && ui.small_button("→").clicked() { swap = Some((i, i + 1)); }
                        });
                    }
                    if let Some((a, b)) = swap { self.cfg.sidebar_order.swap(a, b); changed = true; }
                });
                if !self.cfg.hidden_ui.is_empty() && ui.small_button("Show everything again").clicked() { self.cfg.hidden_ui.clear(); changed = true; }
                ui.add_space(8.0);
                ui.label(RichText::new("Browsing").semi());
                changed |= ui.checkbox(&mut self.cfg.throw_to_trash, "Throw to Trash animation").changed();
                { let label = if self.icons.theme.is_empty() { "Use the system icon theme for folders".to_string() } else { format!("Use the system icon theme for folders ({})", self.icons.theme) }; if ui.checkbox(&mut self.cfg.use_theme_icons, label).changed() { self.icons.enabled = self.cfg.use_theme_icons; changed = true; } }
                changed |= ui.checkbox(&mut self.cfg.show_hidden, "Show hidden files").changed();
                changed |= ui.checkbox(&mut self.cfg.show_ext_rtl, "Show extensions in Hebrew / Arabic names").changed();
                changed |= ui.checkbox(&mut self.cfg.folders_first, "Folders first").changed();
                changed |= ui.checkbox(&mut self.cfg.single_click, "Single click opens items").changed();
                changed |= ui.checkbox(&mut self.cfg.preview_pane, "Show preview pane").changed();
                ui.horizontal(|ui| {
                    ui.label("Default view");
                    for (v, n) in [("details", "Details"), ("grid", "Grid"), ("list", "List"), ("columns", "Columns"), ("photos", "Photos")] { if ui.selectable_label(self.cfg.view == v, n).clicked() { self.cfg.view = v.into(); changed = true; } }
                });
                ui.add_space(8.0);
                ui.label(RichText::new("Files").semi());
                changed |= ui.checkbox(&mut self.cfg.confirm_trash, "Confirm before moving to Trash").changed();
                changed |= ui.checkbox(&mut self.cfg.verify_copy, "Verify copies byte-by-byte").changed();
                ui.horizontal(|ui| {
                    ui.label("On name conflicts");
                    for (v, n) in [("ask", "Ask"), ("rename", "Keep both"), ("overwrite", "Replace"), ("skip", "Skip")] { if ui.selectable_label(self.cfg.conflict == v, n).clicked() { self.cfg.conflict = v.into(); changed = true; } }
                });
                ui.horizontal(|ui| { ui.label("Copy speed limit (MB/s, 0 = off)"); let mut v = self.cfg.speed_limit_mb; num_text(ui, &mut v, 60.0); if v != self.cfg.speed_limit_mb { self.cfg.speed_limit_mb = v; changed = true; } });
                ui.horizontal(|ui| { ui.label("Terminal"); changed |= ui.add(egui::TextEdit::singleline(&mut self.cfg.terminal).hint_text("auto-detect (konsole, kitty …)").desired_width(220.0)).changed(); });
                ui.add_space(8.0);
                ui.label(RichText::new("Custom actions (context menu → Actions)").semi());
                ui.label(RichText::new("Shell command; selected files are passed as \"$@\". Example: code \"$@\"").color(muted).small());
                let mut del = None;
                for (i, a) in self.cfg.actions.iter().enumerate() { ui.horizontal(|ui| { ui.label(RichText::new(&a[0]).semi()); ui.label(RichText::new(&a[1]).monospace().color(muted)); if ui.small_button("Remove").clicked() { del = Some(i); } }); }
                if let Some(i) = del { self.cfg.actions.remove(i); changed = true; }
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_action.0).hint_text("Name").desired_width(110.0));
                    ui.add(egui::TextEdit::singleline(&mut self.new_action.1).hint_text("command").desired_width(220.0));
                    if ui.button("Add").clicked() && !self.new_action.0.is_empty() && !self.new_action.1.is_empty() { self.cfg.actions.push([std::mem::take(&mut self.new_action.0), std::mem::take(&mut self.new_action.1)]); changed = true; }
                });
                ui.add_space(8.0);
                ui.label(RichText::new("Keyboard shortcuts").semi());
                ui.label(RichText::new(if self.capture.is_some() { "Press the new key combination (Esc to cancel)…" } else { "Click a shortcut, then press the keys you want. Arrows, Enter, Home/End and Space stay fixed." }).color(muted).small());
                for act in crate::keymap::ACTIONS {
                    ui.horizontal(|ui| {
                        ui.add_sized([250.0, 22.0], egui::Label::new(act.label).truncate());
                        let cur = crate::keymap::effective(&self.cfg, act).to_string();
                        let text = if self.capture == Some(act.id) { "Press keys…".to_string() } else if cur.is_empty() { "Unassigned".to_string() } else { cur.clone() };
                        if ui.add(egui::Button::new(RichText::new(text).monospace().size(12.5)).min_size(vec2(130.0, 22.0))).clicked() { self.capture = Some(act.id); }
                        if cur != act.default && ui.small_button("Reset").clicked() { crate::keymap::reset(&mut self.cfg, act.id); changed = true; }
                    });
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Saved sessions").semi());
                if self.cfg.sessions.is_empty() { ui.label(RichText::new("None yet — use the palette (Ctrl+K) → “Save session”.").color(muted)); }
                let names: Vec<String> = { let mut v: Vec<_> = self.cfg.sessions.keys().cloned().collect(); v.sort(); v };
                for n in names { ui.horizontal(|ui| { ui.label(&n); if ui.small_button("Open").clicked() { self.cmds.push(Cmd::OpenSession(n.clone())); } if ui.small_button("Delete").clicked() { self.cmds.push(Cmd::DeleteSession(n.clone())); } }); }
            });
            if ok_only(ui, "Done", accent) { open = false; }
        });
        if changed || theme_changed { self.cfg_dirty = true; }
        if theme_changed { self.theme_dirty = true; }
        if changed { self.refresh_views(); }
        if esc(ctx) && self.capture.is_none() { open = false; }
        open
    }
}

fn batch_ui(ui: &mut Ui, st: &mut BatchState, accent: Color32, muted: Color32) -> i32 {
    let mut res = 0;
    ui.horizontal_wrapped(|ui| {
        for (m, n) in [(BMode::Replace, "Find & replace"), (BMode::Regex, "Regex"), (BMode::Number, "Numbering"), (BMode::Case, "Case"), (BMode::Extension, "Extension"), (BMode::Insert, "Insert text")] { ui.selectable_value(&mut st.mode, m, n); }
    });
    ui.add_space(4.0);
    match st.mode {
        BMode::Replace | BMode::Regex => { ui.horizontal(|ui| { ui.label("Find"); crate::rtl::field(ui, "bf-find", &mut st.find, 200.0, ""); ui.label("Replace with"); crate::rtl::field(ui, "bf-replace", &mut st.replace, 200.0, ""); }); }
        BMode::Number => { ui.horizontal(|ui| { ui.label("Base name"); crate::rtl::field(ui, "bf-base", &mut st.base, 160.0, ""); ui.label("Start"); num_text(ui, &mut st.start, 50.0); ui.label("Digits"); num_text(ui, &mut st.pad, 36.0); }); }
        BMode::Case => { ui.horizontal(|ui| { for (i, n) in ["lowercase", "UPPERCASE", "Title Case", "spaces to _"].iter().enumerate() { ui.selectable_value(&mut st.case, i as u8, *n); } }); }
        BMode::Extension => { ui.horizontal(|ui| { ui.label("New extension"); crate::rtl::field(ui, "bf-ext", &mut st.ext, 100.0, ""); }); }
        BMode::Insert => { ui.horizontal(|ui| { ui.label("Text"); crate::rtl::field(ui, "bf-text", &mut st.text, 160.0, ""); ui.checkbox(&mut st.at_end, "at end"); if !st.at_end { ui.label("at position"); num_text(ui, &mut st.pos, 40.0); } }); }
    }
    ui.checkbox(&mut st.keep_ext, "Keep file extension");
    ui.add_space(6.0);
    let pairs = st.compute();
    let mut names = std::collections::HashSet::new();
    let dup = pairs.iter().any(|(_, n)| !names.insert(n.clone())) || pairs.iter().any(|(p, n)| p.with_file_name(n).exists() && p.file_name().map(|f| f.to_string_lossy() != n.as_str()).unwrap_or(false) && !st.paths.contains(&p.with_file_name(n)));
    egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
        egui::Grid::new("batch_prev").num_columns(3).spacing([10.0, 3.0]).striped(true).show(ui, |ui| {
            for (p, n) in &pairs {
                let old = p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                ui.label(RichText::new(&old).color(muted)); { let (r, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover()); icons::paint(ui.painter(), r, Ic::Forward, muted); }
                ui.label(if *n == old { RichText::new(n.as_str()).color(muted) } else { RichText::new(n.as_str()).color(accent) });
                ui.end_row();
            }
        });
    });
    if dup { ui.colored_label(Color32::from_rgb(235, 90, 90), "Some new names collide — adjust the pattern."); }
    let changed = pairs.iter().filter(|(p, n)| p.file_name().map(|f| f.to_string_lossy() != n.as_str()).unwrap_or(false)).count();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{changed} of {} will change", pairs.len())).color(muted));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(!dup && changed > 0, egui::Button::new(RichText::new("Rename").color(crate::theme::on(accent)).semi()).fill(accent).min_size(vec2(90.0, 28.0))).clicked() { res = 1; }
            if ui.add(egui::Button::new("Cancel").min_size(vec2(80.0, 28.0))).clicked() { res = 2; }
        });
    });
    res
}

pub fn shortcuts_ui(ui: &mut Ui, muted: Color32) {
    let rows = [
        ("Ctrl+K", "Command palette"), ("Ctrl+T / Ctrl+W", "New / close tab"), ("Ctrl+Tab", "Next tab"), ("Alt+Left/Right/Up, Backspace", "Back / forward / up"),
        ("Ctrl+L", "Edit path"), ("Ctrl+F", "Filter this folder"), ("Ctrl+Shift+F", "Search subfolders"), ("Space / F3", "Quick look"),
        ("F2", "Rename"), ("Ctrl+M", "Batch rename"), ("Del / Shift+Del", "Trash / delete permanently"), ("Ctrl+C / X / V", "Copy / cut / paste"),
        ("Ctrl+Z / Ctrl+Y", "Undo / redo"), ("Ctrl+A / Ctrl+I", "Select all / invert"), ("Ctrl+Shift+N", "New folder"), ("Alt+Enter", "Properties"),
        ("Ctrl+H", "Show hidden"), ("Ctrl+1…4", "Details / grid / list / columns"), ("F11 / Ctrl+B", "Preview pane / sidebar"), ("Ctrl+Shift+D", "Split view"),
        ("Tab", "Switch pane (split)"), ("F5 / F6", "Copy / move to other pane (split)"), ("Ctrl+Shift+E", "Convert images"), ("Type letters", "Jump to item"),
    ];
    egui::Grid::new("sc").num_columns(2).spacing([24.0, 5.0]).show(ui, |ui| { for (k, d) in rows { ui.label(RichText::new(k).semi()); ui.label(RichText::new(d).color(muted)); ui.end_row(); } });
}

pub enum PaletteResult { Close, Run(Vec<Cmd>) }

fn fuzzy(q: &str, s: &str) -> Option<i32> {
    if q.is_empty() { return Some(0); }
    let (q, s) = (q.to_lowercase(), s.to_lowercase());
    if let Some(i) = s.find(&q) { return Some(100 - i as i32); }
    let mut it = s.chars();
    let mut score = 0;
    for qc in q.chars() { loop { match it.next() { Some(c) if c == qc => { score += 1; break; } Some(_) => {} None => return None } } }
    Some(score)
}

impl App {
    fn palette_items(&self) -> Vec<(String, String, Vec<Cmd>)> {
        let mut v: Vec<(String, String, Vec<Cmd>)> = Vec::new();
        let a = |v: &mut Vec<_>, n: &str, k: &str, c: Cmd| v.push((n.to_string(), k.to_string(), vec![c]));
        a(&mut v, "New tab", "Ctrl+T", Cmd::NewTab(self.panes[self.focus].tab().path.clone()));
        a(&mut v, "New folder", "Ctrl+Shift+N", Cmd::NewFolder);
        a(&mut v, "New file", "", Cmd::NewFile);
        a(&mut v, "Search subfolders…", "Ctrl+Shift+F", Cmd::StartSearch);
        a(&mut v, "Toggle split view", "Ctrl+Shift+D", Cmd::ToggleSplit);
        a(&mut v, "Layout: Single pane", "", Cmd::SetPaneLayout("single".into()));
        a(&mut v, "Layout: Two columns", "", Cmd::SetPaneLayout("two_cols".into()));
        a(&mut v, "Layout: Two rows", "", Cmd::SetPaneLayout("two_rows".into()));
        a(&mut v, "Layout: Three panes", "", Cmd::SetPaneLayout("three".into()));
        a(&mut v, "Layout: Four panes (2×2)", "", Cmd::SetPaneLayout("four".into()));
        a(&mut v, "Save pane layout…", "", Cmd::SaveLayout);
        for n in self.cfg.saved_layouts.keys() { a(&mut v, &format!("Load layout: {n}"), "", Cmd::LoadLayout(n.clone())); }
        a(&mut v, "Toggle Drawer (file shelf)", "", Cmd::ToggleDrawer);
        a(&mut v, "Free Up Space (caches & heavy files)…", "", Cmd::FreeUpSpace);
        a(&mut v, "Add web bookmark…", "", Cmd::AddWebBookmark);
        a(&mut v, "Toggle preview pane", "F11", Cmd::TogglePreview);
        a(&mut v, "Toggle sidebar", "Ctrl+B", Cmd::ToggleSidebar);
        a(&mut v, "Show / hide hidden files", "Ctrl+H", Cmd::ToggleHidden);
        a(&mut v, "View: Details", "Ctrl+1", Cmd::SetView(ViewMode::Details));
        a(&mut v, "View: Grid", "Ctrl+2", Cmd::SetView(ViewMode::Grid));
        a(&mut v, "View: List", "Ctrl+3", Cmd::SetView(ViewMode::List));
        a(&mut v, "View: Columns", "Ctrl+4", Cmd::SetView(ViewMode::Columns));
        a(&mut v, "View: Photos", "Ctrl+5", Cmd::SetView(ViewMode::Photos));
        a(&mut v, "Sort by name", "", Cmd::SetSort(fsx::SortKey::Name));
        a(&mut v, "Sort by date modified", "", Cmd::SetSort(fsx::SortKey::Modified));
        a(&mut v, "Sort by size", "", Cmd::SetSort(fsx::SortKey::Size));
        a(&mut v, "Sort by type", "", Cmd::SetSort(fsx::SortKey::Kind));
        a(&mut v, "Calculate folder sizes", "", Cmd::FolderSizes);
        a(&mut v, "Analyze disk usage…", "", Cmd::DiskUsage(self.panes[self.focus].tab().path.clone()));
        for (i, ac) in self.cfg.actions.iter().enumerate() { let t = self.panes[self.focus].tab(); a(&mut v, &format!("Action: {}", ac[0]), "", Cmd::RunAction(i, t.selection(), t.path.clone())); }
        a(&mut v, "Select by pattern…", "", Cmd::SelectPattern);
        a(&mut v, "Batch rename…", "Ctrl+M", Cmd::BatchRename);
        a(&mut v, "Convert images…", "Ctrl+Shift+E", Cmd::Convert);
        a(&mut v, "Open terminal here", "", Cmd::OpenTerminal(self.panes[self.focus].tab().path.clone()));
        a(&mut v, "Undo", "Ctrl+Z", Cmd::Undo);
        a(&mut v, "Redo", "Ctrl+Y", Cmd::Redo);
        a(&mut v, "Connect to server…", "", Cmd::Connect);
        a(&mut v, "Open Trash", "", Cmd::GoTrash);
        a(&mut v, "Empty Trash", "", Cmd::EmptyTrash);
        a(&mut v, "Save session…", "", Cmd::SaveSession);
        a(&mut v, "Settings", "", Cmd::Settings);
        a(&mut v, "Keyboard shortcuts", "", Cmd::Shortcuts);
        a(&mut v, "New window", "Ctrl+N", Cmd::NewWindow);
        a(&mut v, "About", "", Cmd::About);
    a(&mut v, "Show the welcome and tour", "", Cmd::Welcome);
        for n in self.cfg.sessions.keys() { a(&mut v, &format!("Open session: {n}"), "", Cmd::OpenSession(n.clone())); }
        for (i, n) in icons::TAG_NAMES.iter().enumerate() { a(&mut v, &format!("Show tagged: {n}"), "", Cmd::FilterTag(i as u8)); }
        if let Some(h) = dirs::home_dir() { a(&mut v, "Go to Home", "", Cmd::Go(h)); }
        a(&mut v, "Go to This PC", "", Cmd::Go(PathBuf::from(COMPUTER)));
        for p in &self.cfg.pinned { a(&mut v, &format!("Go to {p}"), "pinned", Cmd::Go(PathBuf::from(p))); }
        for p in &self.cfg.recent { a(&mut v, &format!("Go to {p}"), "recent", Cmd::Go(PathBuf::from(p))); }
        for d in &self.drives { if let Some(m) = &d.mount { a(&mut v, &format!("Go to drive {}", d.label), "", Cmd::Go(m.clone())); } }
        v
    }

    fn palette_ui(&mut self, ctx: &Context, query: &mut String, sel: &mut usize) -> Option<PaletteResult> {
        let mut result = None;
        let bd = backdrop(ctx, 90);
        let mut items: Vec<(i32, String, String, Vec<Cmd>)> = Vec::new();
        // typed path
        let q = query.trim();
        if q.starts_with('/') || q.starts_with('~') {
            let p = if let Some(r) = q.strip_prefix('~') { dirs::home_dir().unwrap_or_default().join(r.trim_start_matches('/')) } else { PathBuf::from(q) };
            if p.exists() { items.push((10_000, format!("Go to {}", p.display()), "path".into(), vec![Cmd::Open(p)])); }
        }
        for (n, k, c) in self.palette_items() { if let Some(s) = fuzzy(q, &n) { items.push((s, n, k, c)); } }
        // indexed file search through plocate: debounced, run off the UI thread
        let qs = q.to_string();
        if qs.chars().count() >= 2 && !qs.starts_with('/') && !qs.starts_with('~') {
            if self.pal_q != qs { self.pal_q = qs.clone(); self.pal_changed = std::time::Instant::now(); }
            if self.pal_launched != self.pal_q {
                if self.pal_changed.elapsed() > std::time::Duration::from_millis(160) {
                    self.pal_launched = self.pal_q.clone();
                    let (res, n, qq) = (self.pal_res.clone(), self.notify.clone(), qs.clone());
                    std::thread::spawn(move || {
                        let o = std::process::Command::new("plocate").args(["-i", "-l", "300", "-b", "--"]).arg(&qq).output();
                        let mut v: Vec<PathBuf> = o.map(|o| String::from_utf8_lossy(&o.stdout).lines().map(PathBuf::from).filter(|p| p.exists()).collect()).unwrap_or_default();
                        let home = dirs::home_dir();
                        v.sort_by_key(|p| (!home.as_ref().map(|h| p.starts_with(h)).unwrap_or(false), p.to_string_lossy().len()));
                        v.truncate(12);
                        *res.lock().unwrap() = (qq, v); n();
                    });
                } else { ctx.request_repaint_after(std::time::Duration::from_millis(170)); }
            }
            let (rq, files) = self.pal_res.lock().unwrap().clone();
            if rq == qs {
                for (idx, p) in files.iter().take(8).enumerate() {
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let par = p.parent().map(|x| x.display().to_string()).unwrap_or_default();
                    let short = if par.chars().count() > 40 { format!("…{}", par.chars().rev().take(38).collect::<Vec<_>>().into_iter().rev().collect::<String>()) } else { par };
                    items.push((50 - idx as i32, name, short, vec![if p.is_dir() { Cmd::Go(p.clone()) } else { Cmd::ShowInFolder(p.clone()) }]));
                }
            }
        }
        items.sort_by(|a, b| b.0.cmp(&a.0));
        items.truncate(14);
        *sel = (*sel).min(items.len().saturating_sub(1));
        let (down, up, ent, esc_k) = ctx.input(|i| (i.key_pressed(Key::ArrowDown), i.key_pressed(Key::ArrowUp), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
        if down { *sel = (*sel + 1).min(items.len().saturating_sub(1)); }
        if up { *sel = sel.saturating_sub(1); }
        let (muted, pal) = (self.pal.muted, self.pal);
        egui::Window::new("palette").title_bar(false).collapsible(false).resizable(false).anchor(Align2::CENTER_TOP, [0.0, 90.0]).fixed_size([560.0, 0.0]).order(egui::Order::Foreground).show(ctx, |ui| {
            let r = { let id = ui.make_persistent_id("palette-query"); let o = crate::rtl::EditOpts::new(ui, f32::INFINITY).hint("Type a command, folder or path…").font(egui::FontId::proportional(16.0)).margin(egui::Margin::symmetric(10, 8)); crate::rtl::edit(ui, id, query, &o).response };
            r.request_focus();
            ui.add_space(4.0);
            for (i, (_, name, key, cmds)) in items.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), egui::Sense::click());
                if i == *sel { ui.painter().rect_filled(rect, 6.0, pal.sel); } else if resp.hovered() { ui.painter().rect_filled(rect, 6.0, pal.hover); }
                ui.painter().text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, name, egui::FontId::proportional(14.0), pal.text);
                ui.painter().text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, key, egui::FontId::proportional(12.0), muted);
                if resp.clicked() { result = Some(PaletteResult::Run(cmds.clone())); }
            }
            if items.is_empty() { ui.label(RichText::new("No matches").color(muted)); }
        });
        if ent { if let Some((_, _, _, c)) = items.get(*sel) { result = Some(PaletteResult::Run(c.clone())); } }
        if esc_k || bd { result = Some(PaletteResult::Close); }
        let _ = Ic::Search;
        result
    }
}

