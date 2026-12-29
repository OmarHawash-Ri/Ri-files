// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Folder tree in the sidebar. A folder is read only when it is opened, off the UI thread, and forgotten when it is closed,
//! so a closed tree costs nothing.
use crate::{model::Cmd, config::Config, fsx::Entry, icons::{self, Ic}, jobs::Notify, theme::{self, Pal}, themeicons::ThemeIcons, views};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect, Sense, Ui};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}, sync::mpsc};

/// Most subfolders listed under one folder: the tree is for finding your way, the file view shows everything.
const MAX: usize = 300;

#[derive(Default)]
pub struct Tree {
    open: HashSet<PathBuf>,
    kids: HashMap<PathBuf, Vec<PathBuf>>,
    loading: HashSet<PathBuf>,
    chan: Option<(mpsc::Sender<(PathBuf, Vec<PathBuf>)>, mpsc::Receiver<(PathBuf, Vec<PathBuf>)>)>,
}

fn subfolders(dir: &Path, hidden: bool) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && (hidden || !e.file_name().to_string_lossy().starts_with('.')))
        .map(|e| e.path()).collect();
    v.sort_by_cached_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default());
    v.truncate(MAX);
    v
}

/// The colour a folder gets in the tree: the one the user chose, else the colour of its kind (as in Favorites).
fn tint(cfg: &Config, p: &Path) -> Option<Color32> {
    icons::folder_color(cfg, p).or_else(|| {
        let kinds = [(dirs::desktop_dir(), [41, 182, 198]), (dirs::download_dir(), [61, 187, 122]), (dirs::document_dir(), [86, 143, 245]),
            (dirs::picture_dir(), [208, 107, 216]), (dirs::audio_dir(), [66, 194, 140]), (dirs::video_dir(), [239, 106, 120])];
        kinds.into_iter().find(|(d, _)| d.as_deref() == Some(p)).map(|(_, c)| Color32::from_rgb(c[0], c[1], c[2]))
    })
}

/// Everything a row needs to draw itself and its menu.
pub struct View<'a> { pub current: &'a Path, pub cfg: &'a Config, pub icons: &'a mut ThemeIcons, pub cmds: &'a mut Vec<Cmd>, pub pal: &'a Pal, pub notify: &'a Notify }

impl Tree {
    /// Opens a folder (and reads it in the background).
    pub fn expand(&mut self, p: PathBuf, hidden: bool, notify: &Notify) {
        self.open.insert(p.clone());
        if self.kids.contains_key(&p) || !self.loading.insert(p.clone()) { return; }
        let tx = self.chan.get_or_insert_with(mpsc::channel).0.clone();
        let n = notify.clone();
        std::thread::spawn(move || { let v = subfolders(&p, hidden); let _ = tx.send((p, v)); n(); });
    }

    fn collapse(&mut self, p: &Path) {
        self.open.retain(|o| !o.starts_with(p));
        self.kids.retain(|k, _| !k.starts_with(p));
    }

    /// Draws the tree under `root`.
    pub fn show(&mut self, ui: &mut Ui, root: &Path, v: &mut View) {
        if let Some((_, rx)) = &self.chan {
            while let Ok((p, k)) = rx.try_recv() { self.loading.remove(&p); if self.open.contains(&p) { self.kids.insert(p, k); } }
        }
        self.node(ui, root.to_path_buf(), 0, v);
    }

    fn node(&mut self, ui: &mut Ui, p: PathBuf, depth: usize, v: &mut View) {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
        let open = self.open.contains(&p);
        let x = rect.left() + 6.0 + depth as f32 * 12.0;
        let arrow = Rect::from_min_size(pos2(x, rect.top()), vec2(16.0, rect.height()));
        if ui.is_rect_visible(rect) {
            let pal = v.pal;
            let active = v.current == p;
            if active { ui.painter().rect_filled(rect, theme::RADIUS, pal.sel); } else if resp.hovered() { ui.painter().rect_filled(rect, theme::RADIUS, pal.hover); }
            // an opened folder with no subfolders has nothing to unfold
            if self.kids.get(&p).is_none_or(|k| !k.is_empty()) {
                icons::paint(ui.painter(), Rect::from_center_size(arrow.center(), vec2(11.0, 11.0)), if open { Ic::ChevronDown } else { Ic::ChevronRight }, pal.faint);
            }
            // the same folder icon as the file list
            let slot = Rect::from_center_size(pos2(x + 26.0, rect.center().y), vec2(18.0, 18.0));
            let chosen = v.cfg.folder_colors.get(p.to_string_lossy().as_ref()).map(|s| s.as_str());
            match v.icons.folder(ui.ctx(), &p, chosen, 18.0 * ui.ctx().pixels_per_point()) {
                Some(t) => { ui.painter().image(t.id(), slot, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
                None => {
                    let e = Entry { name: String::new(), path: PathBuf::new(), is_dir: true, is_link: false, size: 0, mtime: 0, mode: 0, hidden: false, ext: String::new() };
                    icons::paint_entry_c(ui.painter(), slot, &e, pal, tint(v.cfg, &p));
                }
            }
            let name = if depth == 0 { "Home".to_string() } else { p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() };
            ui.painter().with_clip_rect(rect).text(pos2(x + 40.0, rect.center().y), Align2::LEFT_CENTER, crate::rtl::display(&name), FontId::proportional(13.0), if active { pal.text } else { pal.muted });
        }
        if resp.clicked() {
            if resp.interact_pointer_pos().is_some_and(|m| arrow.contains(m)) {
                if open { self.collapse(&p); } else { self.expand(p.clone(), v.cfg.show_hidden, v.notify); }
            } else {
                v.cmds.push(Cmd::Go(p.clone()));
            }
        }
        if resp.middle_clicked() { v.cmds.push(Cmd::OpenNewTab(p.clone())); }
        resp.context_menu(|ui| {
            views::flat_menu(ui);
            if views::item(ui, "Open in new tab", "") { v.cmds.push(Cmd::OpenNewTab(p.clone())); }
            if views::item(ui, "Open terminal here", "") { v.cmds.push(Cmd::OpenTerminal(p.clone())); }
            ui.add_space(4.0);
            ui.label(egui::RichText::new("Folder color").size(11.5).color(v.pal.faint));
            let ids: Vec<&str> = if v.icons.available() && !v.icons.colors.is_empty() { v.icons.colors.clone() } else { crate::themeicons::COLORS.iter().map(|c| c.0).collect() };
            let cur = v.cfg.folder_colors.get(p.to_string_lossy().as_ref()).cloned();
            if let Some(c) = views::color_swatches(ui, &ids, cur.as_deref(), v.pal) { v.cmds.push(Cmd::SetFolderColor(vec![p.clone()], c)); ui.close(); }
        });
        if self.open.contains(&p) {
            for k in self.kids.get(&p).cloned().unwrap_or_default() { self.node(ui, k, depth + 1, v); }
        }
    }
}
