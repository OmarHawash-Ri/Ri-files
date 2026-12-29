// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! File views: details, grid, compact list and Miller columns. All rows are virtualized.
use crate::{
    apps::App,
    config::Config,
    fsx::{self, Entry},
    icons::{self, Ic},
    model::*,
    theme::Pal,
};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Response, Sense, Ui};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

pub const ROW_H: f32 = crate::theme::ROW_H;

// ---------- thumbnail texture cache ----------
pub struct ThumbCache { pub th: crate::thumbs::Thumbs, tex: HashMap<PathBuf, egui::TextureHandle>, order: VecDeque<PathBuf> }
impl ThumbCache {
    pub fn new(notify: crate::jobs::Notify) -> Self { ThumbCache { th: crate::thumbs::Thumbs::new(notify), tex: HashMap::new(), order: VecDeque::new() } }
    pub fn poll(&mut self, ctx: &egui::Context) {
        for d in self.th.poll() {
            if d.w == 0 { continue; }
            let img = egui::ColorImage::from_rgba_unmultiplied([d.w, d.h], &d.rgba);
            let h = ctx.load_texture(d.path.to_string_lossy(), img, egui::TextureOptions::LINEAR);
            self.order.push_back(d.path.clone());
            self.tex.insert(d.path, h);
            while self.order.len() > 320 { if let Some(o) = self.order.pop_front() { self.tex.remove(&o); } }
        }
    }
    pub fn get(&mut self, e: &Entry) -> Option<egui::TextureHandle> {
        if e.is_dir || !crate::thumbs::wants_thumb(&e.ext) { return None; }
        if let Some(t) = self.tex.get(&e.path) { return Some(t.clone()); }
        self.th.request(&e.path);
        None
    }
}

// ---------- "Open with" cache (computed off-thread) ----------
#[derive(Clone, Default)]
pub struct AppCache { map: Arc<Mutex<HashMap<String, Vec<App>>>>, pending: Arc<Mutex<HashSet<String>>> }
impl AppCache {
    pub fn clear(&self) { self.map.lock().unwrap().clear(); }
    pub fn get(&self, e: &Entry, notify: &crate::jobs::Notify) -> Option<Vec<App>> {
        let key = if e.is_dir { "inode/directory".to_string() } else if e.ext.is_empty() { e.name.clone() } else { e.ext.clone() };
        if let Some(v) = self.map.lock().unwrap().get(&key) { return Some(v.clone()); }
        if self.pending.lock().unwrap().insert(key.clone()) {
            let (m, path, n) = (self.map.clone(), e.path.clone(), notify.clone());
            std::thread::spawn(move || { let mime = if path.is_dir() { "inode/directory".into() } else { crate::apps::mime_of(&path) }; let a = crate::apps::apps_for(&mime); m.lock().unwrap().insert(key, a); n(); });
        }
        None
    }
}

pub struct ViewCtx<'a> {
    pub pal: &'a Pal,
    pub cfg: &'a Config,
    pub cmds: &'a mut Vec<Cmd>,
    pub thumbs: &'a mut ThumbCache,
    pub cut: &'a HashSet<PathBuf>,
    pub can_paste: bool,
    pub pane: usize,
    pub focused: bool,
    pub apps: &'a AppCache,
    pub notify: &'a crate::jobs::Notify,
    pub pinned: &'a [String],
    pub rename: &'a mut Option<RenameSt>,
    pub icons: &'a mut crate::themeicons::ThemeIcons,
    pub cascade: &'a mut crate::extras::Cascade,
    pub folder_peek: &'a mut crate::extras::FolderPeek,
    pub kde_devices: &'a [crate::extras::KdeDevice],
}

#[derive(Clone, Copy)]
enum Act { Click, Toggle, Range, Open, Context, Drag }

/// Inline rename editor drawn over a name. Returns true while this entry is being edited.
fn rename_box(ui: &mut Ui, rect: Rect, e: &Entry, vc: &mut ViewCtx, center: bool) -> bool {
    let Some(r) = vc.rename.as_mut() else { return false };
    if r.path != e.path { return false; }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let id = egui::Id::new(("rename-box", &r.path));
    let o = crate::rtl::EditOpts::new(&child, rect.width()).font(FontId::proportional(14.0)).margin(egui::Margin::symmetric(6, 3)).center(center).colors(vc.pal.text, vc.pal.faint, vc.pal.accent);
    let out = crate::rtl::edit(&mut child, id, &mut r.text, &o);
    if r.first {
        out.response.request_focus();
        let end = if e.is_dir { r.text.chars().count() } else { r.text.rfind('.').filter(|&i| i > 0).map(|i| r.text[..i].chars().count()).unwrap_or_else(|| r.text.chars().count()) };
        crate::rtl::select_range(ui.ctx(), id, 0, end);
        r.first = false;
    } else if out.response.lost_focus() {
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if esc { *vc.rename = None; } else { let (p, t) = (r.path.clone(), r.text.clone()); *vc.rename = None; vc.cmds.push(Cmd::CommitRename(p, t)); }
    }
    true
}

/// One file/folder glyph: the system theme's (coloured) folder icon when available, else the built-in vector.
fn draw_entry(ui: &Ui, p: &egui::Painter, r: Rect, e: &Entry, vc: &mut ViewCtx) {
    if e.is_dir {
        let col = vc.cfg.folder_colors.get(e.path.to_string_lossy().as_ref()).map(|s| s.as_str());
        let px = r.width() * ui.ctx().pixels_per_point();
        if let Some(tex) = vc.icons.folder(ui.ctx(), &e.path, col, px) {
            let dim = vc.cut.contains(&e.path) || e.hidden;
            p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), if dim { Color32::from_white_alpha(130) } else { Color32::WHITE });
        } else {
            icons::paint_entry_c(p, r, e, vc.pal, icons::folder_color(vc.cfg, &e.path));
        }
        if let Some(em) = vc.cfg.folder_emblems.get(e.path.to_string_lossy().as_ref()).filter(|k| crate::extras::EMBLEMS.contains(&k.as_str())) {
            let br = Rect::from_center_size(pos2(r.right() - r.width() * 0.22, r.bottom() - r.height() * 0.22), vec2((r.width() * 0.42).max(14.0), (r.height() * 0.42).max(14.0)));
            p.circle_filled(br.center(), br.width() * 0.5, vc.pal.accent);
            crate::extras::paint_emblem(p, br.shrink(br.width() * 0.16), em, crate::theme::on(vc.pal.accent));
        }
        return;
    }
    icons::paint_entry_c(p, r, e, vc.pal, None);
}

/// A row of colour dots. Returns the picked colour id (`Some(None)` = "Default").
pub fn color_swatches(ui: &mut Ui, ids: &[&str], current: Option<&str>, pal: &Pal) -> Option<Option<String>> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
        ui.set_max_width(MENU_W - 16.0);
        let (r, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
        ui.painter().circle_filled(r.center(), if current.is_none() { 8.5 } else { 7.0 }, pal.press);
        ui.painter().circle_filled(r.center(), 3.5, pal.faint);
        if resp.on_hover_text("Default").clicked() { picked = Some(None); }
        for id in ids {
            let Some(col) = crate::themeicons::color_rgb(id) else { continue };
            let (r, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
            let sel = current == Some(*id);
            if sel { ui.painter().circle_filled(r.center(), 9.0, pal.text.gamma_multiply(0.35)); }
            ui.painter().circle_filled(r.center(), if sel { 7.0 } else if resp.hovered() { 8.0 } else { 7.0 }, col);
            if resp.on_hover_text(*id).clicked() { picked = Some(Some(id.to_string())); }
        }
    });
    picked
}

fn modifiers(ui: &Ui) -> egui::Modifiers { ui.input(|i| i.modifiers) }

fn tag_of(cfg: &Config, p: &Path) -> Option<u8> { cfg.tags.get(p.to_string_lossy().as_ref()).copied() }

/// Handles click/drag/drop/context-menu behaviour for one item. Returns the action to apply to the selection.
fn item_interact(ui: &Ui, resp: &Response, e: &Entry, selected: bool, vc: &mut ViewCtx, vi: usize, acts: &mut Vec<(usize, Act)>, tab_sel: &dyn Fn() -> Vec<PathBuf>) {
    let m = modifiers(ui);
    if resp.clicked_by(egui::PointerButton::Primary) {
        if m.shift { acts.push((vi, Act::Range)); } else if m.ctrl { acts.push((vi, Act::Toggle)); } else {
            acts.push((vi, Act::Click));
            if vc.cfg.single_click { acts.push((vi, Act::Open)); }
        }
    }
    if resp.double_clicked() && !vc.cfg.single_click { acts.push((vi, Act::Open)); }
    if resp.secondary_clicked() && !selected { acts.push((vi, Act::Click)); }
    if resp.drag_started_by(egui::PointerButton::Primary) {
        if !selected { acts.push((vi, Act::Click)); }
        acts.push((vi, Act::Drag));
        let paths = if selected { tab_sel() } else { vec![e.path.clone()] };
        resp.dnd_set_drag_payload(DragPaths(paths));
    }
    if e.is_dir && !is_trash_entry(e) {
        if resp.dnd_hover_payload::<DragPaths>().is_some() {
            vc.cascade.note_drag_hover(e.path.clone(), resp.rect);
        } else if resp.hovered() {
            vc.folder_peek.note_hover(e.path.clone(), resp.rect);
        }
        if let Some(p) = resp.dnd_release_payload::<DragPaths>() {
            if !p.0.iter().any(|x| x == &e.path) { vc.cmds.push(Cmd::Drop(p.0.clone(), e.path.clone(), m.ctrl)); }
        }
    }
    let _ = (Act::Context,);
}
fn is_trash_entry(e: &Entry) -> bool { crate::trash::in_trash(&e.path) }

fn drop_highlight(ui: &Ui, resp: &Response, e: &Entry, vc: &ViewCtx, rect: Rect) {
    if e.is_dir && resp.dnd_hover_payload::<DragPaths>().is_some() {
        ui.painter().rect_filled(rect.shrink(1.0), 6.0, vc.pal.accent.gamma_multiply(0.28));
    }
}

fn apply_acts(tab: &mut Tab, acts: Vec<(usize, Act)>, vc: &mut ViewCtx) {
    for (vi, a) in acts {
        match a {
            Act::Click => { tab.select_only(vi); }
            Act::Toggle => tab.toggle(vi),
            Act::Range => tab.select_range(vi, false),
            Act::Open => { if let Some(e) = tab.entry_at(vi) { vc.cmds.push(Cmd::Open(e.path.clone())); } }
            Act::Drag => {}
            Act::Context => {}
        }
    }
}

// ---------- context menus ----------
/// Menu entries (including sub-menu openers) share one flat look.
pub fn flat_menu(ui: &mut Ui) { let w = &mut ui.visuals_mut().widgets; w.inactive.weak_bg_fill = Color32::TRANSPARENT; w.inactive.bg_fill = Color32::TRANSPARENT; }

fn menu_icon(label: &str) -> Option<Ic> {
    Some(match label {
        "Open" | "Open in new tab" | "Open terminal here" | "New folder" | "Paste into folder" | "Pin to sidebar" => match label { "Open terminal here" => Ic::Code, "New folder" => Ic::Plus, "Pin to sidebar" => Ic::Star, "Open in new tab" => Ic::Plus, _ => Ic::Folder },
        "Cut" => Ic::Cut, "Copy" | "Copy path" => Ic::Copy, "Paste" => Ic::Paste,
        "Rename" | "Batch rename…" => Ic::Rename, "Move to Trash" | "Delete permanently" | "Empty Trash" => Ic::Trash,
        "Restore" => Ic::Undo, "Refresh" => Ic::Refresh, "Properties" => Ic::Gear, "New file" => Ic::Doc,
        "Select all" | "Invert selection" | "Select by pattern…" => Ic::Check, "Show hidden files" => Ic::Eye,
        "Extract here" | "Extract to…" | "ZIP archive" | "tar.gz archive" | "7z archive" => Ic::Archive, "Convert images…" => Ic::Image,
        "Calculate folder sizes" | "Analyze disk usage…" => Ic::Drive,
        _ => return None,
    })
}

pub const MENU_W: f32 = 210.0;

pub fn item(ui: &mut Ui, label: &str, shortcut: &str) -> bool {
    let w = ui.available_width().min(MENU_W);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 24.0), Sense::click());
    let pal = ui.visuals().widgets.noninteractive.fg_stroke.color;
    if resp.hovered() { ui.painter().rect_filled(rect, 6.0, ui.visuals().widgets.hovered.bg_fill); }
    let faint = pal.gamma_multiply(0.55);
    // a leading "> " marks the row that is switched on (and "    " one that is not): drawn as a tick, not as text
    let on = label.starts_with("> ");
    let toggle = on || label.starts_with("    ");
    let label = if on { &label[2..] } else { label.trim_start() };
    if let Some(ic) = if toggle { on.then_some(Ic::Check) } else { menu_icon(label) } { icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(13.0, 13.0)), ic, pal.gamma_multiply(0.85)); }
    ui.painter().text(pos2(rect.left() + 32.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(13.5), pal);
    if !shortcut.is_empty() { ui.painter().text(pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, shortcut, FontId::proportional(11.5), faint); }
    let r = resp.clicked();
    if r { ui.close(); }
    r
}

/// Menu row for an application: its real icon, name, and a "default" tag.
pub fn app_item(ui: &mut Ui, icons: &mut crate::themeicons::ThemeIcons, a: &App) -> bool {
    let w = ui.available_width().max(230.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 26.0), Sense::click());
    let pal = ui.visuals().widgets.noninteractive.fg_stroke.color;
    if resp.hovered() { ui.painter().rect_filled(rect, 6.0, ui.visuals().widgets.hovered.bg_fill); }
    let ir = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(18.0, 18.0));
    match icons.app_icon(ui.ctx(), &a.icon, 18.0) {
        Some(t) => { ui.painter().image(t.id(), ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
        None => icons::paint(ui.painter(), ir.shrink(2.0), Ic::Code, pal.gamma_multiply(0.7)),
    }
    ui.painter().text(pos2(rect.left() + 36.0, rect.center().y), Align2::LEFT_CENTER, &a.name, FontId::proportional(13.5), pal);
    if a.is_default { ui.painter().text(pos2(rect.right() - 8.0, rect.center().y), Align2::RIGHT_CENTER, "default", FontId::proportional(11.5), pal.gamma_multiply(0.55)); }
    let r = resp.clicked();
    if r { ui.close(); }
    r
}

pub fn entry_menu(ui: &mut Ui, e: &Entry, paths: Vec<PathBuf>, vc: &mut ViewCtx, in_trash: bool) {
    ui.set_width(MENU_W);
    flat_menu(ui);
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.spacing_mut().button_padding = vec2(8.0, 3.0);
    if in_trash {
        if item(ui, "Restore", "") { vc.cmds.push(Cmd::RestoreTrash(paths.clone())); }
        if item(ui, "Delete permanently", "Del") { vc.cmds.push(Cmd::DeleteTrash(paths.clone())); }
        ui.add_space(2.0);
        if item(ui, "Empty Trash", "") { vc.cmds.push(Cmd::EmptyTrash); }
        return;
    }
    let multi = paths.len() > 1;
    // the four everyday actions as a row of icons on top
    {
        let w = ui.available_width();
        let (row, _) = ui.allocate_exact_size(vec2(w, 54.0), Sense::hover());
        let cell = w / 4.0;
        for (k, (ic, label)) in [(Ic::Cut, "Cut"), (Ic::Copy, "Copy"), (Ic::Rename, if multi { "Batch" } else { "Rename" }), (Ic::Trash, "Delete")].into_iter().enumerate() {
            let rect = Rect::from_min_size(pos2(row.left() + cell * k as f32, row.top()), vec2(cell, row.height()));
            let r = ui.interact(rect, ui.id().with(("quick", k)), Sense::click());
            if r.hovered() { ui.painter().rect_filled(rect.shrink2(vec2(2.0, 2.0)), 8.0, vc.pal.hover); }
            icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.center().x, rect.top() + 18.0), vec2(18.0, 18.0)), ic, vc.pal.text);
            ui.painter().text(pos2(rect.center().x, rect.top() + 39.0), Align2::CENTER_CENTER, label, FontId::proportional(11.5), vc.pal.muted);
            if r.clicked() {
                match k {
                    0 => vc.cmds.push(Cmd::Cut),
                    1 => vc.cmds.push(Cmd::Copy),
                    2 => vc.cmds.push(if multi { Cmd::BatchRename } else { Cmd::Rename(e.path.clone()) }),
                    _ => vc.cmds.push(Cmd::Trash(paths.clone())),
                }
                ui.close();
            }
        }
        ui.separator();
    }
    if item(ui, "Open", "Enter") { vc.cmds.push(Cmd::Open(e.path.clone())); }
    if e.is_dir {
        if item(ui, "Open in new tab", "Ctrl+Enter") { vc.cmds.push(Cmd::OpenNewTab(e.path.clone())); }
        if item(ui, "Open terminal here", "") { vc.cmds.push(Cmd::OpenTerminal(e.path.clone())); }
    } else {
        if let Some(dir) = e.path.parent() { if item(ui, "Open terminal here", "") { vc.cmds.push(Cmd::OpenTerminal(dir.to_path_buf())); } }
        ui.menu_button("      Open with", |ui| {
            ui.set_min_width(230.0);
            match vc.apps.get(e, vc.notify) {
                None => { ui.label("Loading…"); }
                Some(list) => {
                    if list.is_empty() { ui.label("No applications found"); }
                    for a in &list { if app_item(ui, vc.icons, a) { vc.cmds.push(Cmd::OpenWith(a.clone(), paths.clone())); } }
                    ui.add_space(2.0);
                    if item(ui, "Choose application…", "") { vc.cmds.push(Cmd::OpenWithPicker(paths.clone())); }
                }
            }
        });
        if item(ui, "Show in folder", "") { vc.cmds.push(Cmd::ShowInFolder(e.path.clone())); }
    }
    ui.add_space(2.0);
    if e.is_dir && vc.can_paste && item(ui, "Paste into folder", "") { vc.cmds.push(Cmd::PasteInto(e.path.clone())); }
    if item(ui, "Add to Drawer", "") { vc.cmds.push(Cmd::AddToDrawer(paths.clone())); }
    if !vc.kde_devices.is_empty() {
        ui.menu_button("      Send via KDE Connect", |ui| {
            for dev in vc.kde_devices {
                if item(ui, &dev.name, "") { vc.cmds.push(Cmd::KdeSend(dev.id.clone(), paths.clone())); }
            }
        });
    }
    if item(ui, "Copy path", "") { vc.cmds.push(Cmd::CopyPath(paths.clone())); }
    ui.add_space(2.0);
    ui.menu_button("      Compress", |ui| {
        if item(ui, "ZIP archive", "") { vc.cmds.push(Cmd::Compress(crate::archive::Format::Zip)); }
        if item(ui, "tar.gz archive", "") { vc.cmds.push(Cmd::Compress(crate::archive::Format::TarGz)); }
        if item(ui, "7z archive", "") { vc.cmds.push(Cmd::Compress(crate::archive::Format::SevenZ)); }
    });
    if crate::archive::is_archive(&e.path) {
        if item(ui, "Extract here", "") { vc.cmds.push(Cmd::ExtractHere); }
        if item(ui, "Extract to…", "") { vc.cmds.push(Cmd::ExtractTo); }
    }
    if fsx::media_kind(e) == fsx::Media::Image && item(ui, "Convert images…", "Ctrl+Shift+E") { vc.cmds.push(Cmd::Convert); }
    ui.menu_button("      Tag", |ui| {
        for (i, n) in icons::TAG_NAMES.iter().enumerate() {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                ui.painter().circle_filled(r.center(), 5.0, icons::tag_color(i as u8));
                if item(ui, n, "") { vc.cmds.push(Cmd::SetTag(paths.clone(), Some(i as u8))); }
            });
        }
        if item(ui, "Clear tag", "") { vc.cmds.push(Cmd::SetTag(paths.clone(), None)); }
    });
    {
        let dirs: Vec<PathBuf> = paths.iter().filter(|p| p.is_dir()).cloned().collect();
        if !dirs.is_empty() {
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Folder color").size(11.5).color(vc.pal.faint));
            let ids: Vec<&str> = if vc.icons.available() && !vc.icons.colors.is_empty() { vc.icons.colors.clone() } else { crate::themeicons::COLORS.iter().map(|c| c.0).collect() };
            let cur = if dirs.len() == 1 { vc.cfg.folder_colors.get(dirs[0].to_string_lossy().as_ref()).cloned() } else { None };
            if let Some(p) = color_swatches(ui, &ids, cur.as_deref(), vc.pal) { vc.cmds.push(Cmd::SetFolderColor(dirs.clone(), p)); ui.close(); }
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Folder emblem").size(11.5).color(vc.pal.faint));
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                let cur_em = if dirs.len() == 1 { vc.cfg.folder_emblems.get(dirs[0].to_string_lossy().as_ref()).cloned() } else { None };
                if ui.selectable_label(cur_em.is_none(), "None").clicked() { vc.cmds.push(Cmd::SetFolderEmblem(dirs.clone(), None)); ui.close(); }
                for ek in crate::extras::EMBLEMS {
                    let (rect, resp) = ui.allocate_exact_size(vec2(22.0, 20.0), Sense::click());
                    if cur_em.as_deref() == Some(*ek) { ui.painter().rect_filled(rect, 4.0, vc.pal.sel); } else if resp.hovered() { ui.painter().rect_filled(rect, 4.0, vc.pal.hover); }
                    crate::extras::paint_emblem(ui.painter(), Rect::from_center_size(rect.center(), vec2(15.0, 15.0)), ek, vc.pal.text);
                    if resp.on_hover_text(*ek).clicked() { vc.cmds.push(Cmd::SetFolderEmblem(dirs.clone(), Some((*ek).to_string()))); ui.close(); }
                }
            });
            ui.add_space(4.0);
        }
    }
    if e.is_dir && !multi && item(ui, "Pin to sidebar", "") { vc.cmds.push(Cmd::Pin(e.path.clone())); }
    if !vc.cfg.actions.is_empty() {
        ui.menu_button("      Actions", |ui| {
            for (i, a) in vc.cfg.actions.iter().enumerate() { if item(ui, &a[0], "") { vc.cmds.push(Cmd::RunAction(i, paths.clone(), e.path.parent().map(|p| p.to_path_buf()).unwrap_or_default())); } }
        });
    }
    ui.add_space(2.0);
    if item(ui, "Properties", "Alt+Enter") { vc.cmds.push(Cmd::Properties(paths)); }
}

pub fn background_menu(ui: &mut Ui, tab: &Tab, vc: &mut ViewCtx) {
    ui.set_width(MENU_W);
    flat_menu(ui);
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.spacing_mut().button_padding = vec2(8.0, 3.0);
    if is_trash(&tab.path) {
        if item(ui, "Empty Trash", "") { vc.cmds.push(Cmd::EmptyTrash); }
        if item(ui, "Refresh", "F5") { vc.cmds.push(Cmd::Refresh); }
        return;
    }
    if is_computer(&tab.path) || is_recent(&tab.path) { if item(ui, "Refresh", "F5") { vc.cmds.push(Cmd::Refresh); } return; }
    if item(ui, "New folder", "Ctrl+Shift+N") { vc.cmds.push(Cmd::NewFolder); }
    if item(ui, "New file", "") { vc.cmds.push(Cmd::NewFile); }
    if vc.can_paste && item(ui, "Paste", "Ctrl+V") { vc.cmds.push(Cmd::Paste); }
    ui.add_space(2.0);
    if item(ui, "Open terminal here", "") { vc.cmds.push(Cmd::OpenTerminal(tab.path.clone())); }
    if item(ui, "Select all", "Ctrl+A") { vc.cmds.push(Cmd::SelectAll); }
    if item(ui, "Invert selection", "") { vc.cmds.push(Cmd::InvertSel); }
    if item(ui, "Select by pattern…", "") { vc.cmds.push(Cmd::SelectPattern); }
    ui.add_space(2.0);
    ui.menu_button("      View", |ui| {
        for (m, n) in [(ViewMode::Details, "Details"), (ViewMode::Grid, "Grid"), (ViewMode::List, "List"), (ViewMode::Columns, "Columns"), (ViewMode::Photos, "Photos")] {
            if item(ui, &format!("{}{}", if tab.mode == m { "> " } else { "    " }, n), "") { vc.cmds.push(Cmd::SetView(m)); }
        }
        view_toggles(ui, vc.cfg, vc.cmds);
    });
    ui.menu_button("      Sort by", |ui| {
        for (k, n) in [(fsx::SortKey::Name, "Name"), (fsx::SortKey::Modified, "Date modified"), (fsx::SortKey::Size, "Size"), (fsx::SortKey::Kind, "Type")] {
            if item(ui, &format!("{}{}", if tab.sort_key == k { "> " } else { "    " }, n), "") { vc.cmds.push(Cmd::SetSort(k)); }
        }
        ui.add_space(2.0);
        if item(ui, if tab.sort_asc { "Switch to descending" } else { "Switch to ascending" }, "") { vc.cmds.push(Cmd::ToggleSortDir); }
    });
    if item(ui, if vc.cfg.show_hidden { "Hide hidden files" } else { "Show hidden files" }, "Ctrl+H") { vc.cmds.push(Cmd::ToggleHidden); }
    if item(ui, "Calculate folder sizes", "") { vc.cmds.push(Cmd::FolderSizes); }
    if item(ui, "Analyze disk usage…", "") { vc.cmds.push(Cmd::DiskUsage(tab.path.clone())); }
    if item(ui, "Refresh", "F5") { vc.cmds.push(Cmd::Refresh); }
    if !vc.cfg.actions.is_empty() {
        ui.menu_button("      Actions", |ui| { for (i, a) in vc.cfg.actions.iter().enumerate() { if item(ui, &a[0], "") { vc.cmds.push(Cmd::RunAction(i, vec![], tab.path.clone())); } } });
    }
    ui.add_space(2.0);
    if item(ui, "Properties", "") { vc.cmds.push(Cmd::Properties(vec![tab.path.clone()])); }
}

// ---------- shared painting bits ----------
fn row_bg(ui: &Ui, rect: Rect, selected: bool, hovered: bool, cursor: bool, vc: &ViewCtx, round: f32) { row_bg2(ui, rect, selected, hovered, cursor, vc, round, true) }

fn row_bg2(ui: &Ui, rect: Rect, selected: bool, hovered: bool, cursor: bool, vc: &ViewCtx, round: f32, pill: bool) {
    let p = ui.painter();
    if selected {
        p.rect_filled(rect, round, vc.pal.sel);
        // rustyfiles' accent pill on the leading edge
        if pill { let h = (rect.height() * 0.5).clamp(10.0, 22.0); p.rect_filled(Rect::from_center_size(pos2(rect.left() + 3.0, rect.center().y), vec2(3.0, h)), 1.5, vc.pal.accent); }
    } else if hovered || (cursor && vc.focused) { p.rect_filled(rect, round, vc.pal.hover); }
}

fn text_color(e: &Entry, vc: &ViewCtx) -> Color32 {
    let c = vc.pal.text;
    if vc.cut.contains(&e.path) || e.hidden { c.gamma_multiply(0.5) } else { c }
}

fn tag_dot(ui: &Ui, vc: &ViewCtx, e: &Entry, at: egui::Pos2) {
    if let Some(t) = tag_of(vc.cfg, &e.path) { ui.painter().circle_filled(at, 4.0, icons::tag_color(t)); }
}

// ---------- entry point ----------
pub fn show(ui: &mut Ui, tab: &mut Tab, vc: &mut ViewCtx) {
    if let Some(err) = tab.error.clone() {
        ui.centered_and_justified(|ui| { ui.colored_label(Color32::from_rgb(235, 90, 90), format!("Cannot open this folder: {err}")); });
        return;
    }
    let area = ui.available_rect_before_wrap();
    // background interaction first, so rows (added later) take priority
    let bg = ui.interact(area, ui.scope_id().with(("bg", vc.pane)), Sense::click_and_drag());
    let mut rects: Vec<(usize, Rect)> = Vec::new();
    match tab.mode {
        ViewMode::Details => details(ui, tab, vc, &mut rects),
        ViewMode::Grid => grid(ui, tab, vc, &mut rects),
        ViewMode::List => list(ui, tab, vc, &mut rects),
        ViewMode::Columns => columns(ui, tab, vc, &mut rects),
        ViewMode::Photos => photos(ui, tab, vc, &mut rects),
    }
    background(ui, tab, vc, &bg, &rects, area);
    if tab.view.is_empty() && !tab.loading {
        let msg = if tab.search.is_some() { if tab.search.as_ref().map(|s| s.running).unwrap_or(false) { "Searching…" } else { "No results" } } else if !tab.filter.is_empty() { "No items match the filter" } else if is_trash(&tab.path) { "Trash is empty" } else { "This folder is empty" };
        ui.painter().text(area.center(), Align2::CENTER_CENTER, msg, FontId::proportional(14.0), vc.pal.muted);
    }
}

fn background(ui: &mut Ui, tab: &mut Tab, vc: &mut ViewCtx, bg: &Response, rects: &[(usize, Rect)], area: Rect) {
    if bg.clicked() || bg.drag_started() { if !modifiers(ui).ctrl { tab.clear_selection(); } vc.cmds.push(Cmd::FocusPane(vc.pane)); }
    if bg.drag_started_by(egui::PointerButton::Primary) {
        if let Some(p) = bg.interact_pointer_pos() { tab.band = Some((p, tab.selected.clone())); }
    }
    if let Some((origin, base)) = tab.band.clone() {
        if bg.dragged() || ui.input(|i| i.pointer.primary_down()) {
            if let Some(cur) = ui.input(|i| i.pointer.latest_pos()) {
                let r = Rect::from_two_pos(origin, cur).intersect(area);
                let mut sel = if modifiers(ui).ctrl { base } else { HashSet::new() };
                for (vi, rc) in rects { if rc.intersects(r) { if let Some(e) = tab.entry_at(*vi) { sel.insert(e.path.clone()); } } }
                tab.selected = sel;
                ui.painter().rect_filled(r, 4.0, vc.pal.accent.gamma_multiply(0.22));
                ui.ctx().request_repaint();
            }
        } else { tab.band = None; }
    }
    if let Some(p) = bg.dnd_release_payload::<DragPaths>() {
        if !is_special(&tab.path) { vc.cmds.push(Cmd::Drop(p.0.clone(), tab.path.clone(), modifiers(ui).ctrl)); }
    }
    if bg.dnd_hover_payload::<DragPaths>().is_some() && !is_special(&tab.path) {
        ui.painter().rect_filled(area.shrink(2.0), 8.0, vc.pal.accent.gamma_multiply(0.10));
    }
    let tabr: &Tab = tab;
    bg.context_menu(|ui| background_menu(ui, tabr, vc));
}

fn scroll_offset(tab: &mut Tab, row: usize, row_h: f32, view_h: f32) -> Option<f32> {
    tab.scroll_to.take().map(|_| {
        let top = row as f32 * row_h;
        let mut off = tab.scroll_y;
        if top + row_h < off - view_h || top > off + 2.0 * view_h {
            off = top - (view_h - row_h) / 2.0; // far away (show-in-folder, search jumps): centre it
        } else if top < off { off = top; } else if top + row_h > off + view_h { off = top + row_h - view_h; }
        off.max(0.0)
    })
}

// ---------- details ----------
fn details(ui: &mut Ui, tab: &mut Tab, vc: &mut ViewCtx, rects: &mut Vec<(usize, Rect)>) {
    let w = ui.available_width();
    let cw_id = egui::Id::new("details-col-widths");
    let (mut c_mod, mut c_type, mut c_size): (f32, f32, f32) = ui.ctx().data(|d| d.get_temp(cw_id)).unwrap_or((150.0, 140.0, 92.0));
    // columns the user switched off in the View menu (0 width = hidden); Type also drops out when the pane is narrow
    let hid = |k: &str| vc.cfg.hidden_ui.iter().any(|h| h == k);
    let (stored_mod, stored_type, stored_size) = (c_mod, c_type, c_size);
    let (hm, ht, hs) = (hid("col-modified"), hid("col-type") || w <= 560.0, hid("col-size"));
    if hm { c_mod = 0.0; }
    if ht { c_type = 0.0; }
    if hs { c_size = 0.0; }
    // header
    let (hr, _) = ui.allocate_exact_size(vec2(w, 26.0), Sense::hover());
    {   // drag the left edge of a column to widen / narrow it
        let max_total = (w - 34.0 - 160.0).max(200.0);
        let grips = [(0usize, hr.right() - c_size - c_type - c_mod - 16.0), (1, hr.right() - c_size - c_type - 16.0), (2, hr.right() - c_size - 16.0)];
        for (i, gx) in grips {
            if (i == 0 && hm) || (i == 1 && ht) || (i == 2 && hs) { continue; }
            let gr = ui.interact(Rect::from_min_size(pos2(gx - 3.0, hr.top()), vec2(8.0, hr.height())), ui.scope_id().with(("colgrip", vc.pane, i)), Sense::drag());
            if gr.hovered() || gr.dragged() { ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal); ui.painter().line_segment([pos2(gx + 1.0, hr.top() + 5.0), pos2(gx + 1.0, hr.bottom() - 5.0)], egui::Stroke::new(1.5, vc.pal.accent)); }
            if gr.dragged() {
                let d = -gr.drag_delta().x;
                match i { 0 => c_mod += d, 1 => c_type += d, _ => c_size += d }
                if !hm { c_mod = c_mod.clamp(80.0, 320.0); }
                if !hs { c_size = c_size.clamp(60.0, 200.0); }
                if !ht { c_type = c_type.clamp(70.0, 320.0); }
                while c_mod + c_type + c_size > max_total && c_mod > 80.0 && !hm { c_mod -= 1.0; }
                ui.ctx().data_mut(|d| d.insert_temp(cw_id, (if hm { stored_mod } else { c_mod }, if ht { stored_type.max(70.0) } else { c_type }, if hs { stored_size } else { c_size })));
            }
        }
    }
    let searching = tab.search.is_some();
    let cols: [(&str, f32, Option<fsx::SortKey>); 4] = [
        ("Name", hr.left() + 34.0, Some(fsx::SortKey::Name)),
        ("Date modified", hr.right() - c_size - c_type - c_mod - 12.0, Some(fsx::SortKey::Modified)),
        (if searching { "Folder" } else { "Type" }, hr.right() - c_size - c_type - 12.0, Some(fsx::SortKey::Kind)),
        ("Size", hr.right() - 12.0, Some(fsx::SortKey::Size)),
    ];
    for (i, (name, x, key)) in cols.iter().enumerate() {
        if (i == 1 && hm) || (i == 2 && ht) || (i == 3 && hs) { continue; }
        let align = if i == 3 { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
        let width = match i { 0 => 200.0, 1 => c_mod, 2 => c_type, _ => c_size };
        let r = if i == 3 { Rect::from_min_size(pos2(x - width, hr.top()), vec2(width, hr.height())) } else { Rect::from_min_size(pos2(*x, hr.top()), vec2(width, hr.height())) };
        let resp = ui.interact(r, ui.scope_id().with(("hdr", vc.pane, i)), Sense::click());
        let active = key.map(|k| k == tab.sort_key).unwrap_or(false) && !searching;
        let col = if active || resp.hovered() { vc.pal.text } else { vc.pal.faint };
        let tr = ui.painter().text(pos2(*x, hr.center().y), align, name.to_string(), FontId::proportional(12.0), col);
        if active { icons::paint(ui.painter(), Rect::from_center_size(pos2(if i == 3 { tr.left() - 9.0 } else { tr.right() + 9.0 }, hr.center().y), vec2(11.0, 11.0)), if tab.sort_asc { Ic::ChevronUp } else { Ic::ChevronDown }, col); }
        if resp.clicked() { if let Some(k) = key { if tab.sort_key == *k { vc.cmds.push(Cmd::ToggleSortDir); } else { vc.cmds.push(Cmd::SetSort(*k)); } } }
    }

    let n = tab.view.len();
    let view_h = ui.available_height();
    let mut sa = egui::ScrollArea::vertical().id_salt(("details", vc.pane)).auto_shrink([false, false]);
    if let Some(off) = scroll_offset(tab, tab.cursor.unwrap_or(0), ROW_H, view_h) { sa = sa.vertical_scroll_offset(off); }
    let mut acts = Vec::new();
    let out = {
        let t: &Tab = tab;
        sa.show_rows(ui, ROW_H, n, |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for vi in range {
                let e = &t.entries[t.view[vi]];
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::click_and_drag());
                rects.push((vi, rect));
                let selected = t.selected.contains(&e.path);
                row_bg(ui, rect.shrink2(vec2(4.0, 1.0)), selected, resp.hovered(), t.cursor == Some(vi), vc, 6.0);
                drop_highlight(ui, &resp, e, vc, rect);
                let ic = Rect::from_center_size(pos2(rect.left() + 22.0, rect.center().y), vec2(18.0, 18.0));
                draw_entry(ui, &ui.painter().with_clip_rect(rect), ic, e, vc);
                let tc = text_color(e, vc);
                let name_w = (rect.right() - c_size - c_type - c_mod - 24.0) - (rect.left() + 34.0);
                let nr = Rect::from_min_size(pos2(rect.left() + 34.0, rect.top()), vec2(name_w.max(40.0), ROW_H));
                if !rename_box(ui, Rect::from_min_size(pos2(nr.left() - 6.0, rect.top() + 2.0), vec2(nr.width() + 6.0, ROW_H - 4.0)), e, vc, false) {
                    let pn = ui.painter().with_clip_rect(nr);
                    let nm = crate::rtl::fit_display(&pn, shown_name(e, vc.cfg), &FontId::proportional(14.0), nr.width() - 8.0);
                    let tr = pn.text(pos2(nr.left(), rect.center().y), Align2::LEFT_CENTER, nm, FontId::proportional(14.0), tc);
                    tag_dot(ui, vc, e, pos2((tr.right() + 10.0).min(nr.right() - 4.0), rect.center().y));
                }
                let p = ui.painter().with_clip_rect(rect);
                let mc = vc.pal.muted;
                if is_computer(&t.path) { p.text(pos2(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, if e.size > 0 { fsx::human_size(e.size) } else { String::new() }, FontId::proportional(12.5), mc); }
                else {
                    if !hm { p.text(pos2(rect.right() - c_size - c_type - c_mod - 12.0, rect.center().y), Align2::LEFT_CENTER, fsx::format_rel(e.mtime), FontId::proportional(12.5), mc); }
                    if c_type > 0.0 {
                        let s = if searching { e.path.parent().map(|p| p.display().to_string()).unwrap_or_default() } else { fsx::kind_name(e) };
                        ui.painter().with_clip_rect(Rect::from_min_size(pos2(rect.right() - c_size - c_type - 12.0, rect.top()), vec2(c_type - 6.0, ROW_H))).text(pos2(rect.right() - c_size - c_type - 12.0, rect.center().y), Align2::LEFT_CENTER, s, FontId::proportional(12.5), mc);
                    }
                    let size_txt = if e.is_dir { t.dir_sizes.get(&e.path).map(|s| fsx::human_size(*s)).unwrap_or_default() } else if e.pending() && t.loading { String::new() } else { fsx::human_size(e.size) };
                    if !hs { p.text(pos2(rect.right() - 12.0, rect.center().y), Align2::RIGHT_CENTER, size_txt, FontId::proportional(12.5), mc); }
                }
                let in_trash = is_trash(&t.path);
                item_interact(ui, &resp, e, selected, vc, vi, &mut acts, &|| t.selection());
                resp.context_menu(|ui| { let paths = if selected { t.selection() } else { vec![e.path.clone()] }; entry_menu(ui, e, paths, vc, in_trash); });
            }
        })
    };
    tab.scroll_y = out.state.offset().y;
    apply_acts(tab, acts, vc);
}

/// The name as listed: Hebrew/Arabic names hide their extension (the Type column and the icon still say what it is)
/// until "show extensions" is switched on. Renaming and every other place keep the full name.
pub fn shown_name<'a>(e: &'a Entry, cfg: &Config) -> &'a str {
    if !e.is_dir && !cfg.show_ext_rtl && crate::rtl::has_rtl(&e.name) {
        let mut name = e.name.as_str();
        // only a real extension goes: short, letters/digits only ("ת.ז חאלד" has a dot but no extension);
        // an extension repeated by mistake ("file.pdf.pdf") goes too
        let mut first: Option<&str> = None;
        while let Some(dot) = name.rfind('.').filter(|&d| d > 0) {
            let ext = &name[dot + 1..];
            if !fsx::valid_ext(ext) || first.map(|f| !f.eq_ignore_ascii_case(ext)).unwrap_or(false) { break; }
            first = Some(ext);
            name = &name[..dot];
        }
        return name;
    }
    &e.name
}

// ---------- grid ----------
fn name_job(p: &egui::Painter, text: &str, width: f32, color: Color32, size: f32, rows: usize, center: bool) -> egui::text::LayoutJob {
    let mut job;
    if crate::rtl::has_rtl(text) {
        // wrapped in logical order, then shaped line by line (see rtl::wrap_rtl)
        let t = crate::rtl::wrap_rtl(p, text, &FontId::proportional(size), width, rows);
        job = egui::text::LayoutJob::single_section(t, egui::TextFormat { font_id: FontId::proportional(size), color, ..Default::default() });
        job.wrap = egui::text::TextWrapping { max_width: width + 8.0, max_rows: rows, break_anywhere: false, overflow_character: None };
    } else {
        job = egui::text::LayoutJob::single_section(text.to_string(), egui::TextFormat { font_id: FontId::proportional(size), color, ..Default::default() });
        job.wrap = egui::text::TextWrapping { max_width: width, max_rows: rows, break_anywhere: true, overflow_character: Some('…') };
    }
    if center { job.halign = egui::Align::Center; }
    job
}

fn grid(ui: &mut Ui, tab: &mut Tab, vc: &mut ViewCtx, rects: &mut Vec<(usize, Rect)>) {
    let icon = vc.cfg.icon_size.clamp(48.0, 192.0);
    let (cw, ch) = (icon + 28.0, icon + 52.0);
    let w = ui.available_width() - 8.0;
    let cols = ((w / cw).floor() as usize).max(1);
    let n = tab.view.len();
    let nrows = n.div_ceil(cols);
    let view_h = ui.available_height();
    let mut sa = egui::ScrollArea::vertical().id_salt(("grid", vc.pane)).auto_shrink([false, false]);
    if let Some(off) = scroll_offset(tab, tab.cursor.unwrap_or(0) / cols, ch, view_h) { sa = sa.vertical_scroll_offset(off); }
    let mut acts = Vec::new();
    // fetch textures for visible items first (needs &mut thumbs)
    let out = {
        let t: &Tab = tab;
        sa.show_rows(ui, ch, nrows, |ui, range| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for row in range {
                let (rrect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ch), Sense::hover());
                let x0 = rrect.left() + (rrect.width() - cols as f32 * cw).max(0.0) / 2.0;
                for c in 0..cols {
                    let vi = row * cols + c;
                    if vi >= n { break; }
                    let e = &t.entries[t.view[vi]];
                    let rect = Rect::from_min_size(pos2(x0 + c as f32 * cw, rrect.top()), vec2(cw, ch)).shrink(3.0);
                    let resp = ui.interact(rect, ui.scope_id().with(("g", vi)), Sense::click_and_drag());
                    rects.push((vi, rect));
                    let selected = t.selected.contains(&e.path);
                    row_bg2(ui, rect, selected, resp.hovered(), t.cursor == Some(vi), vc, 10.0, false);
                    drop_highlight(ui, &resp, e, vc, rect);
                    let ib = Rect::from_center_size(pos2(rect.center().x, rect.top() + 8.0 + icon / 2.0), vec2(icon, icon));
                    let p = ui.painter();
                    let dim = vc.cut.contains(&e.path) || e.hidden;
                    match vc.thumbs.get(e) {
                        Some(tex) => {
                            let ts = tex.resolution_vec2();
                            let s = (icon / ts.x).min(icon / ts.y);
                            let r = Rect::from_center_size(ib.center(), ts * s);
                            p.rect_filled(r.expand(1.0), 4.0, Color32::from_black_alpha(60));
                            p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), if dim { Color32::from_white_alpha(120) } else { Color32::WHITE });
                        }
                        None => draw_entry(ui, p, Rect::from_center_size(ib.center(), vec2(icon * 0.78, icon * 0.78)), e, vc),
                    }
                    if !rename_box(ui, Rect::from_center_size(pos2(rect.center().x, rect.top() + icon + 26.0), vec2(cw - 8.0, 26.0)), e, vc, true) {
                        let g = ui.painter().layout_job(name_job(ui.painter(), shown_name(e, vc.cfg), cw - 16.0, text_color(e, vc), 12.5, 2, true));
                        ui.painter().galley(pos2(rect.center().x, rect.top() + icon + 14.0), g.clone(), vc.pal.text);
                    }
                    tag_dot(ui, vc, e, pos2(rect.right() - 10.0, rect.top() + 10.0));
                    let in_trash = is_trash(&t.path);
                    item_interact(ui, &resp, e, selected, vc, vi, &mut acts, &|| t.selection());
                    resp.context_menu(|ui| { let paths = if selected { t.selection() } else { vec![e.path.clone()] }; entry_menu(ui, e, paths, vc, in_trash); });
                }
            }
        })
    };
    tab.scroll_y = out.state.offset().y;
    apply_acts(tab, acts, vc);
}

// ---------- compact list (items flow top-to-bottom, then to the next column) ----------
fn list(ui: &mut Ui, tab: &mut Tab, vc: &mut ViewCtx, rects: &mut Vec<(usize, Rect)>) {
    let row_h = 26.0;
    let col_w = 250.0;
    let avail_h = ui.available_height() - 14.0;
    let per = ((avail_h / row_h).floor() as usize).max(1);
    let n = tab.view.len();
    let ncols = n.div_ceil(per).max(1);
    let mut acts = Vec::new();
    {
        let t: &Tab = tab;
        egui::ScrollArea::horizontal().id_salt(("list", vc.pane)).auto_shrink([false, false]).show_viewport(ui, |ui, vp| {
            let (area, _) = ui.allocate_exact_size(vec2(ncols as f32 * col_w, per as f32 * row_h), Sense::hover());
            let first = (vp.min.x / col_w).floor().max(0.0) as usize;
            let last = ((vp.max.x / col_w).ceil() as usize).min(ncols);
            for c in first..last {
                for r in 0..per {
                    let vi = c * per + r;
                    if vi >= n { break; }
                    let e = &t.entries[t.view[vi]];
                    let rect = Rect::from_min_size(pos2(area.left() + c as f32 * col_w, area.top() + r as f32 * row_h), vec2(col_w - 6.0, row_h));
                    let resp = ui.interact(rect, ui.scope_id().with(("l", vi)), Sense::click_and_drag());
                    rects.push((vi, rect));
                    let selected = t.selected.contains(&e.path);
                    row_bg(ui, rect, selected, resp.hovered(), t.cursor == Some(vi), vc, 6.0);
                    drop_highlight(ui, &resp, e, vc, rect);
                    draw_entry(ui, ui.painter(), Rect::from_center_size(pos2(rect.left() + 16.0, rect.center().y), vec2(17.0, 17.0)), e, vc);
                    let nr = Rect::from_min_max(pos2(rect.left() + 30.0, rect.top()), rect.right_bottom());
                    if !rename_box(ui, Rect::from_min_size(pos2(nr.left() - 4.0, rect.top() + 1.0), vec2(nr.width() - 6.0, rect.height() - 2.0)), e, vc, false) {
                        { let pn = ui.painter().with_clip_rect(nr); let nm = crate::rtl::fit_display(&pn, shown_name(e, vc.cfg), &FontId::proportional(13.0), nr.width() - 6.0); pn.text(pos2(nr.left(), rect.center().y), Align2::LEFT_CENTER, nm, FontId::proportional(13.0), text_color(e, vc)); }
                    }
                    tag_dot(ui, vc, e, pos2(rect.right() - 10.0, rect.center().y));
                    let in_trash = is_trash(&t.path);
                    item_interact(ui, &resp, e, selected, vc, vi, &mut acts, &|| t.selection());
                    resp.context_menu(|ui| { let paths = if selected { t.selection() } else { vec![e.path.clone()] }; entry_menu(ui, e, paths, vc, in_trash); });
                }
            }
        });
    }
    if let Some(i) = tab.scroll_to.take() { let _ = i; }
    apply_acts(tab, acts, vc);
}

// ---------- Miller columns ----------
fn columns(ui: &mut Ui, tab: &mut Tab, vc: &mut ViewCtx, rects: &mut Vec<(usize, Rect)>) {
    let col_w = 250.0;
    let mut acts = Vec::new();
    let mut go: Option<PathBuf> = None;
    let id = ui.scope_id().with(("cols", vc.pane));
    egui::ScrollArea::horizontal().id_salt(id).auto_shrink([false, false]).stick_to_right(true).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let h = ui.available_height();
            // ancestor columns
            for (ci, col) in tab.cols.iter().enumerate() {
                let (rect, _) = ui.allocate_exact_size(vec2(col_w, h), Sense::hover());
                let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
                cui.set_clip_rect(rect.intersect(ui.clip_rect()));
                egui::ScrollArea::vertical().id_salt((id, ci)).auto_shrink([false, false]).show_rows(&mut cui, ROW_H, col.entries.len(), |ui, range| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for i in range {
                        let e = &col.entries[i];
                        if !vc.cfg.show_hidden && e.hidden { continue; }
                        let (r, resp) = ui.allocate_exact_size(vec2(col_w - 2.0, ROW_H), Sense::click());
                        let is_chain = col.scroll_to.as_ref().map(|c| c == &e.path).unwrap_or(false);
                        row_bg(ui, r.shrink2(vec2(4.0, 1.0)), is_chain, resp.hovered(), false, vc, 6.0);
                        draw_entry(ui, ui.painter(), Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), vec2(17.0, 17.0)), e, vc);
                        { let pn = ui.painter().with_clip_rect(Rect::from_min_max(pos2(r.left() + 34.0, r.top()), pos2(r.right() - 20.0, r.bottom()))); let nm = crate::rtl::fit_display(&pn, shown_name(e, vc.cfg), &FontId::proportional(13.0), r.width() - 60.0); pn.text(pos2(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, nm, FontId::proportional(13.0), text_color(e, vc)); }
                        if e.is_dir { icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 14.0, r.center().y), vec2(12.0, 12.0)), Ic::ChevronRight, vc.pal.muted); }
                        if resp.clicked() { go = Some(e.path.clone()); }
                        if resp.double_clicked() && !e.is_dir { vc.cmds.push(Cmd::Open(e.path.clone())); }
                    }
                });
            }
            // current directory column
            let (rect, _) = ui.allocate_exact_size(vec2(col_w.max(ui.available_width().min(col_w * 1.4)), h), Sense::hover());
            let mut cui = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
            cui.set_clip_rect(rect.intersect(ui.clip_rect()));
            let n = tab.view.len();
            let view_h = rect.height();
            let mut sa = egui::ScrollArea::vertical().id_salt((id, "cur")).auto_shrink([false, false]);
            if let Some(off) = scroll_offset(tab, tab.cursor.unwrap_or(0), ROW_H, view_h) { sa = sa.vertical_scroll_offset(off); }
            let t: &Tab = tab;
            let out = sa.show_rows(&mut cui, ROW_H, n, |ui, range| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for vi in range {
                    let e = &t.entries[t.view[vi]];
                    let (r, resp) = ui.allocate_exact_size(vec2(rect.width() - 2.0, ROW_H), Sense::click_and_drag());
                    rects.push((vi, r));
                    let selected = t.selected.contains(&e.path);
                    row_bg(ui, r.shrink2(vec2(4.0, 1.0)), selected, resp.hovered(), t.cursor == Some(vi), vc, 6.0);
                    drop_highlight(ui, &resp, e, vc, r);
                    draw_entry(ui, ui.painter(), Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), vec2(17.0, 17.0)), e, vc);
                    { let pn = ui.painter().with_clip_rect(Rect::from_min_max(pos2(r.left() + 34.0, r.top()), pos2(r.right() - 20.0, r.bottom()))); let nm = crate::rtl::fit_display(&pn, shown_name(e, vc.cfg), &FontId::proportional(13.0), r.width() - 60.0); pn.text(pos2(r.left() + 34.0, r.center().y), Align2::LEFT_CENTER, nm, FontId::proportional(13.0), text_color(e, vc)); }
                    if e.is_dir { icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 14.0, r.center().y), vec2(12.0, 12.0)), Ic::ChevronRight, vc.pal.muted); }
                    tag_dot(ui, vc, e, pos2(r.right() - 30.0, r.center().y));
                    let in_trash = is_trash(&t.path);
                    // folders: single click navigates (Miller behaviour)
                    item_interact(ui, &resp, e, selected, vc, vi, &mut acts, &|| t.selection());
                    if resp.clicked() && e.is_dir && !modifiers(ui).ctrl && !modifiers(ui).shift { go = Some(e.path.clone()); }
                    resp.context_menu(|ui| { let paths = if selected { t.selection() } else { vec![e.path.clone()] }; entry_menu(ui, e, paths, vc, in_trash); });
                }
            });
            tab.scroll_y = out.state.offset().y;
        });
    });
    apply_acts(tab, acts, vc);
    if let Some(p) = go { vc.cmds.push(Cmd::Go(p)); }
}

// ---------- photos: uncropped pictures grouped under month headings ----------
pub fn photo_cell(icon: f32) -> f32 { (icon * 1.35).clamp(110.0, 260.0) }
pub fn photo_cols(width: f32, icon: f32) -> usize { ((width / (photo_cell(icon) + 6.0)).floor() as usize).max(1) }

enum PRow { Head(String), Cells(usize, usize) }

/// Rows top to bottom: a heading whenever the month changes, then the items of that month, `cols` per row.
fn photo_rows(tab: &Tab, cols: usize) -> Vec<PRow> {
    let mut rows = Vec::new();
    let mut run_start = 0usize;
    let mut last: Option<((i32, u32), i64)> = None; // (month, day bucket) of the previous item
    let mut cur_month = None;
    let n = tab.view.len();
    let flush = |rows: &mut Vec<PRow>, from: usize, to: usize| { let mut i = from; while i < to { let c = cols.min(to - i); rows.push(PRow::Cells(i, c)); i += c; } };
    for vi in 0..n {
        let e = &tab.entries[tab.view[vi]];
        let day = e.mtime.div_euclid(86_400);
        let month = match last { Some((m, d)) if d == day => m, _ => fsx::year_month(e.mtime) };
        last = Some((month, day));
        // folders keep their own leading group so they never get lost between months
        let key = if e.is_dir { None } else { Some(month) };
        if vi == 0 || key != cur_month {
            if vi > 0 { flush(&mut rows, run_start, vi); }
            run_start = vi;
            cur_month = key;
            rows.push(PRow::Head(match key { Some(m) => fsx::month_label(m), None => "Folders".into() }));
        }
    }
    if n > 0 { flush(&mut rows, run_start, n); }
    rows
}

fn photos(ui: &mut Ui, tab: &mut Tab, vc: &mut ViewCtx, rects: &mut Vec<(usize, Rect)>) {
    let icon = vc.cfg.icon_size.clamp(48.0, 192.0);
    let cell = photo_cell(icon);
    let gap = 6.0;
    let w = ui.available_width() - 8.0;
    let cols = photo_cols(w, icon);
    let (head_h, row_h) = (38.0, cell + gap + 20.0);
    let rows = photo_rows(tab, cols);
    // y of every row
    let mut ys = Vec::with_capacity(rows.len());
    let mut y = 0.0f32;
    for r in &rows { ys.push(y); y += match r { PRow::Head(_) => head_h, PRow::Cells(..) => row_h }; }
    let total = y + 8.0;
    // Collect month/year headings for the timeline scrubber
    let headings: Vec<(String, f32)> = rows.iter().enumerate().filter_map(|(ri, r)| match r {
        PRow::Head(label) => Some((label.clone(), ys[ri])),
        _ => None,
    }).collect();
    let show_timeline = headings.len() >= 2;
    let jump_id = ui.id().with(("photos-jump", vc.pane));
    let jump_y: Option<f32> = ui.data_mut(|d| d.remove_temp::<f32>(jump_id));
    let view_h = ui.available_height();
    let area_rect = ui.available_rect_before_wrap();
    let mut sa = egui::ScrollArea::vertical().id_salt(("photos", vc.pane)).auto_shrink([false, false]);
    if let Some(jy) = jump_y {
        sa = sa.vertical_scroll_offset(jy.max(0.0));
    } else if tab.scroll_to.take().is_some() {
        if let Some(cur) = tab.cursor {
            if let Some(ri) = rows.iter().position(|r| matches!(r, PRow::Cells(s, c) if cur >= *s && cur < s + c)) {
                let (top, bottom) = (ys[ri], ys[ri] + row_h);
                let mut off = tab.scroll_y;
                if top < off { off = top; } else if bottom > off + view_h { off = bottom - view_h; }
                sa = sa.vertical_scroll_offset(off.max(0.0));
            }
        }
    }
    let mut acts = Vec::new();
    let out = {
        let t: &Tab = tab;
        sa.show_viewport(ui, |ui, viewport| {
            let (full, _) = ui.allocate_exact_size(vec2(ui.available_width(), total), Sense::hover());
            let x0 = full.left() + (full.width() - cols as f32 * (cell + gap)).max(0.0) / 2.0;
            let first = ys.partition_point(|&yy| yy + row_h < viewport.top()).saturating_sub(1);
            for ri in first..rows.len() {
                if ys[ri] > viewport.bottom() { break; }
                let top = full.top() + ys[ri];
                match &rows[ri] {
                    PRow::Head(text) => { ui.painter().text(pos2(x0 + 4.0, top + head_h - 12.0), Align2::LEFT_BOTTOM, text, FontId::proportional(15.0), vc.pal.text); }
                    PRow::Cells(start, count) => {
                        for c in 0..*count {
                            let vi = start + c;
                            let e = &t.entries[t.view[vi]];
                            let rect = Rect::from_min_size(pos2(x0 + c as f32 * (cell + gap), top), vec2(cell, cell + 20.0));
                            let resp = ui.interact(rect, ui.scope_id().with(("p", vi)), Sense::click_and_drag());
                            rects.push((vi, rect));
                            let selected = t.selected.contains(&e.path);
                            row_bg2(ui, rect, selected, resp.hovered(), t.cursor == Some(vi), vc, 10.0, false);
                            drop_highlight(ui, &resp, e, vc, rect);
                            let ib = Rect::from_min_size(rect.min + vec2(4.0, 4.0), vec2(cell - 8.0, cell - 8.0));
                            let dim = vc.cut.contains(&e.path) || e.hidden;
                            match vc.thumbs.get(e) {
                                Some(tex) => {
                                    let ts = tex.resolution_vec2();
                                    let s = (ib.width() / ts.x).min(ib.height() / ts.y);
                                    let r = Rect::from_center_size(ib.center(), ts * s);
                                    ui.painter().image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), if dim { Color32::from_white_alpha(120) } else { Color32::WHITE });
                                }
                                None => draw_entry(ui, ui.painter(), Rect::from_center_size(ib.center(), vec2(icon * 0.78, icon * 0.78)), e, vc),
                            }
                            if !rename_box(ui, Rect::from_min_size(pos2(rect.left() + 4.0, rect.bottom() - 22.0), vec2(cell - 8.0, 20.0)), e, vc, true) {
                                let g = ui.painter().layout_job(name_job(ui.painter(), shown_name(e, vc.cfg), cell - 12.0, text_color(e, vc), 12.0, 1, true));
                                ui.painter().galley(pos2(rect.center().x, rect.bottom() - 20.0), g, vc.pal.text);
                            }
                            tag_dot(ui, vc, e, pos2(rect.right() - 10.0, rect.top() + 10.0));
                            let in_trash = is_trash(&t.path);
                            item_interact(ui, &resp, e, selected, vc, vi, &mut acts, &|| t.selection());
                            resp.context_menu(|ui| { let paths = if selected { t.selection() } else { vec![e.path.clone()] }; entry_menu(ui, e, paths, vc, in_trash); });
                        }
                    }
                }
            }
        })
    };
    tab.scroll_y = out.state.offset().y;
    if show_timeline {
        // Right-edge timeline scrubber to jump directly to any month/year
        let rail_w = 88.0;
        let rail = Rect::from_min_max(pos2(area_rect.right() - rail_w - 6.0, area_rect.top() + 8.0), pos2(area_rect.right() - 6.0, area_rect.bottom() - 8.0));
        let max_items = ((rail.height() / 22.0) as usize).max(2);
        let step = (headings.len() / max_items).max(1);
        let picked: Vec<(String, f32)> = headings.iter().step_by(step).cloned().collect();
        let pill_h = (picked.len() as f32 * 22.0 + 10.0).min(rail.height());
        let pill = Rect::from_min_size(pos2(rail.left(), rail.top()), vec2(rail_w, pill_h));
        ui.painter().rect_filled(pill, 10.0, vc.pal.card.gamma_multiply(0.82));
        for (idx, (label, hy)) in picked.iter().enumerate() {
            let short = if label.len() > 10 {
                let mut parts = label.split_whitespace();
                let m = parts.next().unwrap_or("");
                let y = parts.next().unwrap_or("");
                format!("{} {}", &m[..m.len().min(3)], y)
            } else { label.clone() };
            let r = Rect::from_min_size(pos2(pill.left() + 4.0, pill.top() + 5.0 + idx as f32 * 22.0), vec2(rail_w - 8.0, 20.0));
            let resp = ui.interact(r, ui.id().with(("tl", vc.pane, idx)), Sense::click());
            let active = tab.scroll_y + 40.0 >= *hy && picked.get(idx + 1).map(|(_, ny)| tab.scroll_y + 40.0 < *ny).unwrap_or(true);
            if active { ui.painter().rect_filled(r, 6.0, vc.pal.accent.gamma_multiply(0.28)); }
            else if resp.hovered() { ui.painter().rect_filled(r, 6.0, vc.pal.hover); }
            ui.painter().text(r.center(), Align2::CENTER_CENTER, short, FontId::proportional(11.0), if active { vc.pal.accent } else { vc.pal.muted });
            if resp.clicked() { ui.data_mut(|d| d.insert_temp(jump_id, *hy)); }
        }
    }
    apply_acts(tab, acts, vc);
}

/// Checkable rows shared by the View menus: Details columns and extensions in Hebrew/Arabic names.
pub fn view_toggles(ui: &mut Ui, cfg: &Config, cmds: &mut Vec<Cmd>) {
    ui.add_space(5.0);
    for (key, label) in [("col-modified", "Date modified"), ("col-type", "Type"), ("col-size", "Size")] {
        let on = !cfg.hidden_ui.iter().any(|h| h == key);
        if item(ui, &format!("{}{}", if on { "> " } else { "    " }, label), "") { cmds.push(Cmd::ToggleUi(key.into())); }
    }
    ui.add_space(5.0);
    if item(ui, &format!("{}Arabic / Hebrew extensions", if cfg.show_ext_rtl { "> " } else { "    " }), "") { cmds.push(Cmd::ToggleExtRtl); }
}
