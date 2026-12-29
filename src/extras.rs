// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Extra interactive features:
//! - The Drawer (file staging shelf across folders)
//! - Spring-loaded cascading hover folders during drag-and-drop
//! - Folder peek on hover (shows a preview strip of what a folder holds)
//! - Stacked drag visual for multi-file drags
//! - Throw-to-Trash crumple & arc animation
//! - Free Up Space (safe cache cleaner + heaviest items finder)
//! - KDE Connect device discovery & file sharing
//! - Path bar autocomplete suggestions
//! - Custom folder emblems
use crate::{fsx, icons::{self, Ic}, jobs::Notify, model::*, theme::{self, Pal, Semi}};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Context, FontId, Frame, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, Ui};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{atomic::{AtomicBool, Ordering::Relaxed}, mpsc::{channel, Receiver}, Arc},
    time::{Duration, Instant},
};

// ============================================================================
// 1. THE DRAWER (file shelf / staging tray)
// ============================================================================
#[derive(Default)]
pub struct Drawer {
    pub open: bool,
    pub items: Vec<PathBuf>,
}

impl Drawer {
    pub fn add(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            if !self.items.contains(&p) { self.items.push(p); }
        }
        if !self.items.is_empty() { self.open = true; }
    }
    pub fn remove(&mut self, p: &Path) { self.items.retain(|x| x != p); }
    pub fn clear(&mut self) { self.items.clear(); }
}

pub fn drawer_ui(drawer: &mut Drawer, cur_dir: &Path, ui: &mut Ui, pal: &Pal, cmds: &mut Vec<Cmd>) {
    let rect = ui.max_rect();
    crate::glass::panel(ui.painter(), rect, 10.0, pal, pal.content);
    let drop_resp = ui.interact(rect, egui::Id::new("drawer-drop"), Sense::hover());
    let hovered_drag = drop_resp.dnd_hover_payload::<DragPaths>().is_some();
    if hovered_drag {
        ui.painter().rect_stroke(rect.shrink(1.0), 10.0, Stroke::new(2.0, pal.accent), egui::StrokeKind::Inside);
    }
    if let Some(dp) = drop_resp.dnd_release_payload::<DragPaths>() {
        drawer.add(dp.0.clone());
        cmds.push(Cmd::Toast(format!("Added {} item(s) to Drawer", dp.0.len())));
    }
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        let (ir, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover());
        icons::paint(ui.painter(), ir, Ic::Folder, pal.accent);
        ui.label(RichText::new(format!("Drawer ({})", drawer.items.len())).semi().size(13.0));
        if drawer.items.is_empty() {
            ui.label(RichText::new("Drop files here from any folder, then move or copy them all at once").size(12.0).color(pal.muted));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(8.0);
            if ui.add(egui::Button::new(RichText::new("×").size(15.0)).frame(false)).on_hover_text("Close Drawer").clicked() { drawer.open = false; }
            if !drawer.items.is_empty() {
                if ui.button("Clear").clicked() { drawer.clear(); }
                let special = is_special(cur_dir);
                if ui.add_enabled(!special, egui::Button::new(RichText::new("Move all here").color(theme::on(pal.accent)).semi()).fill(pal.accent).corner_radius(6)).clicked() {
                    let paths = std::mem::take(&mut drawer.items);
                    cmds.push(Cmd::Drop(paths, cur_dir.to_path_buf(), false));
                }
                if ui.add_enabled(!special, egui::Button::new("Copy all here").corner_radius(6)).clicked() {
                    let paths = drawer.items.clone();
                    cmds.push(Cmd::Drop(paths, cur_dir.to_path_buf(), true));
                }
            }
        });
    });
    if !drawer.items.is_empty() {
        ui.add_space(4.0);
        let mut to_remove = None;
        egui::ScrollArea::horizontal().id_salt("drawer-scroll").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(10.0);
                for (idx, p) in drawer.items.iter().enumerate() {
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string_lossy().into_owned());
                    let is_dir = p.is_dir();
                    let r = Frame::new().fill(pal.surface).corner_radius(8).inner_margin(Margin::symmetric(8, 5)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 5.0;
                            let (ir, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                            icons::paint(ui.painter(), ir, if is_dir { Ic::Folder } else { Ic::Doc }, if is_dir { pal.folder } else { pal.muted });
                            ui.label(RichText::new(&name).size(12.0));
                            if ui.add(egui::Button::new(RichText::new("×").size(12.0).color(pal.muted)).frame(false)).clicked() {
                                to_remove = Some(p.clone());
                            }
                        });
                    }).response;
                    let drag = ui.interact(r.rect, egui::Id::new(("drawer-item", idx)), Sense::drag());
                    if drag.drag_started() {
                        drag.dnd_set_drag_payload(DragPaths(drawer.items.clone()));
                    }
                }
                ui.add_space(10.0);
            });
        });
        if let Some(rem) = to_remove { drawer.remove(&rem); }
    }
}

// ============================================================================
// 2. SPRING-LOADED CASCADING HOVER FOLDERS (drag over folder -> subfolders cascade)
// ============================================================================
pub struct CascadeLevel {
    pub dir: PathBuf,
    pub anchor: Pos2,
    pub subdirs: Vec<PathBuf>,
}

pub struct Cascade {
    pub hover_target: Option<(PathBuf, Instant, Rect)>,
    pub levels: Vec<CascadeLevel>,
    cache: HashMap<PathBuf, Vec<PathBuf>>,
}

impl Default for Cascade {
    fn default() -> Self { Self { hover_target: None, levels: vec![], cache: HashMap::new() } }
}

impl Cascade {
    pub fn clear(&mut self) { self.hover_target = None; self.levels.clear(); }

    fn subdirs_of(&mut self, dir: &Path) -> Vec<PathBuf> {
        if let Some(v) = self.cache.get(dir) { return v.clone(); }
        let mut out: Vec<PathBuf> = fs::read_dir(dir).ok().into_iter().flatten().flatten()
            .filter(|e| !e.file_name().to_string_lossy().starts_with('.') && e.file_type().map(|t| t.is_dir()).unwrap_or(false))
            .map(|e| e.path()).take(24).collect();
        out.sort();
        if self.cache.len() > 128 { self.cache.clear(); }
        self.cache.insert(dir.to_path_buf(), out.clone());
        out
    }

    /// Call from view items when a folder is hovered while dragging files.
    pub fn note_drag_hover(&mut self, dir: PathBuf, rect: Rect) {
        if let Some((cur, _, _)) = &self.hover_target {
            if cur == &dir { return; }
        }
        self.hover_target = Some((dir, Instant::now(), rect));
    }

    pub fn update_and_draw(&mut self, ctx: &Context, pal: &Pal, cmds: &mut Vec<Cmd>) {
        let Some(payload) = egui::DragAndDrop::payload::<DragPaths>(ctx) else {
            self.clear();
            return;
        };
        let drag_paths = payload.0.clone();
        // Check if hovered root folder has been hovered long enough to open level 0
        if let Some((dir, since, rect)) = self.hover_target.clone() {
            if !drag_paths.contains(&dir) {
                let elapsed = since.elapsed();
                if elapsed >= Duration::from_millis(420) {
                    if self.levels.first().map(|l| l.dir != dir).unwrap_or(true) {
                        let subs = self.subdirs_of(&dir);
                        if !subs.is_empty() {
                            let anchor = pos2((rect.right() + 6.0).min(ctx.content_rect().right() - 240.0), rect.top().clamp(50.0, ctx.content_rect().bottom() - 220.0));
                            self.levels = vec![CascadeLevel { dir, anchor, subdirs: subs }];
                        }
                    }
                } else {
                    ctx.request_repaint_after(Duration::from_millis(60));
                }
            }
        }
        if self.levels.is_empty() { return; }

        let ctrl = ctx.input(|i| i.modifiers.ctrl);
        let mut open_next: Option<(usize, PathBuf, Rect)> = None;
        let mut dropped = false;
        let levels_len = self.levels.len();
        for li in 0..levels_len {
            let anchor = self.levels[li].anchor;
            let parent_name = self.levels[li].dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "/".into());
            let subs = self.levels[li].subdirs.clone();
            egui::Area::new(egui::Id::new(("cascade-lvl", li))).order(egui::Order::Foreground).fixed_pos(anchor).show(ctx, |ui| {
                Frame::new().fill(pal.card).corner_radius(10).inner_margin(Margin::same(6))
                    .stroke(Stroke::new(1.0, pal.accent.gamma_multiply(0.45)))
                    .shadow(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(120) })
                    .show(ui, |ui| {
                        ui.set_width(210.0);
                        ui.label(RichText::new(format!("↳ {parent_name}")).size(11.0).color(pal.accent).semi());
                        ui.add_space(2.0);
                        for (si, sub) in subs.iter().enumerate() {
                            let sname = sub.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
                            let hov = resp.hovered() || resp.dnd_hover_payload::<DragPaths>().is_some();
                            if hov { ui.painter().rect_filled(r, 6.0, pal.accent.gamma_multiply(0.28)); }
                            icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 14.0, r.center().y), vec2(15.0, 15.0)), Ic::Folder, pal.folder);
                            ui.painter().text(pos2(r.left() + 28.0, r.center().y), Align2::LEFT_CENTER, &sname, FontId::proportional(12.5), pal.text);
                            icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 10.0, r.center().y), vec2(10.0, 10.0)), Ic::ChevronRight, pal.faint);
                            if hov && !drag_paths.contains(sub) {
                                open_next = Some((li, sub.clone(), r));
                            }
                            if let Some(dp) = resp.dnd_release_payload::<DragPaths>() {
                                if !dp.0.contains(sub) {
                                    cmds.push(Cmd::Drop(dp.0.clone(), sub.clone(), ctrl));
                                    dropped = true;
                                }
                            }
                            let _ = si;
                        }
                    });
            });
        }
        if dropped { self.clear(); return; }
        if let Some((li, sub, rect)) = open_next {
            let need_open = self.levels.get(li + 1).map(|l| l.dir != sub).unwrap_or(true);
            if need_open && li < 4 {
                let subs = self.subdirs_of(&sub);
                if !subs.is_empty() {
                    self.levels.truncate(li + 1);
                    let anchor = pos2((rect.right() + 10.0).min(ctx.content_rect().right() - 220.0), rect.top().clamp(50.0, ctx.content_rect().bottom() - 200.0));
                    self.levels.push(CascadeLevel { dir: sub, anchor, subdirs: subs });
                }
            }
        }
    }
}

// ============================================================================
// 3. FOLDER PEEK ON HOVER (hover a folder -> files peek out)
// ============================================================================
pub struct PeekItem {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
}

pub struct FolderPeek {
    hovered: Option<(PathBuf, Instant, Rect)>,
    seen_this_frame: bool,
    cache: HashMap<PathBuf, (usize, Vec<PeekItem>)>,
    pending: Option<PathBuf>,
    rx: Option<Receiver<(PathBuf, usize, Vec<PeekItem>)>>,
}

impl Default for FolderPeek {
    fn default() -> Self { Self { hovered: None, seen_this_frame: false, cache: HashMap::new(), pending: None, rx: None } }
}

impl FolderPeek {
    pub fn begin_frame(&mut self) {
        self.seen_this_frame = false;
        if let Some(rx) = &self.rx {
            if let Ok((p, total, items)) = rx.try_recv() {
                if self.cache.len() > 96 { self.cache.clear(); }
                self.cache.insert(p, (total, items));
                self.pending = None;
                self.rx = None;
            }
        }
    }

    pub fn note_hover(&mut self, dir: PathBuf, rect: Rect) {
        self.seen_this_frame = true;
        if let Some((cur, _, r)) = &mut self.hovered {
            if cur == &dir { *r = rect; return; }
        }
        self.hovered = Some((dir, Instant::now(), rect));
    }

    pub fn draw(&mut self, ctx: &Context, pal: &Pal, notify: &Notify) {
        if !self.seen_this_frame || egui::DragAndDrop::payload::<DragPaths>(ctx).is_some() {
            self.hovered = None;
            return;
        }
        let Some((dir, since, rect)) = self.hovered.clone() else { return };
        if since.elapsed() < Duration::from_millis(380) {
            ctx.request_repaint_after(Duration::from_millis(60));
            return;
        }
        if !self.cache.contains_key(&dir) {
            if self.pending.as_ref() != Some(&dir) {
                self.pending = Some(dir.clone());
                let (tx, rx) = channel();
                let (d, n) = (dir.clone(), notify.clone());
                std::thread::spawn(move || {
                    let mut total = 0usize;
                    let mut items = Vec::new();
                    if let Ok(rd) = fs::read_dir(&d) {
                        for e in rd.flatten() {
                            let name = e.file_name().to_string_lossy().into_owned();
                            if name.starts_with('.') { continue; }
                            total += 1;
                            if items.len() < 5 {
                                let meta = e.metadata().ok();
                                let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                                let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
                                items.push(PeekItem { name, is_dir, size });
                            }
                        }
                    }
                    items.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then(a.name.cmp(&b.name)));
                    let _ = tx.send((d, total, items));
                    n();
                });
                self.rx = Some(rx);
            }
            return;
        }
        let Some((total, items)) = self.cache.get(&dir) else { return };
        let screen = ctx.content_rect();
        let w = 230.0f32;
        let x = (rect.center().x - w / 2.0).clamp(screen.left() + 12.0, screen.right() - w - 12.0);
        let y = if rect.top() > 190.0 { rect.top() - 12.0 - (items.len().max(1) as f32 * 22.0 + 34.0) } else { rect.bottom() + 8.0 };
        egui::Area::new(egui::Id::new("folder-peek")).order(egui::Order::Tooltip).fixed_pos(pos2(x, y)).interactable(false).show(ctx, |ui| {
            Frame::new().fill(pal.card).corner_radius(10).inner_margin(Margin::same(10))
                .stroke(Stroke::new(1.0, pal.accent.gamma_multiply(0.35)))
                .shadow(egui::Shadow { offset: [0, 8], blur: 22, spread: 0, color: Color32::from_black_alpha(110) })
                .show(ui, |ui| {
                    ui.set_width(w - 20.0);
                    let fname = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&fname).semi().size(12.0));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(format!("{total} items")).size(11.0).color(pal.accent));
                        });
                    });
                    ui.add_space(4.0);
                    if items.is_empty() {
                        ui.label(RichText::new("Empty folder").size(11.5).color(pal.muted));
                    } else {
                        for it in items {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let (ir, _) = ui.allocate_exact_size(vec2(13.0, 13.0), Sense::hover());
                                icons::paint(ui.painter(), ir, if it.is_dir { Ic::Folder } else { Ic::Doc }, if it.is_dir { pal.folder } else { pal.muted });
                                ui.add(egui::Label::new(RichText::new(&it.name).size(11.5)).truncate());
                                if !it.is_dir && it.size > 0 {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new(fsx::human_size(it.size)).size(10.5).color(pal.faint));
                                    });
                                }
                            });
                        }
                        if *total > items.len() {
                            ui.label(RichText::new(format!("+ {} more…", total - items.len())).size(10.5).color(pal.faint));
                        }
                    }
                });
        });
    }
}

// ============================================================================
// 4. DRAG STACK VISUAL (angled layered cards + count badge)
// ============================================================================
pub fn draw_drag_stack(ctx: &Context, paths: &[PathBuf], pal: &Pal) {
    let Some(pos) = ctx.pointer_latest_pos() else { return };
    let ctrl = ctx.input(|i| i.modifiers.ctrl);
    let count = paths.len();
    let first_name = paths.first().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let is_dir = paths.first().map(|p| p.is_dir()).unwrap_or(false);
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("drag-stack")));
    let base = pos + vec2(18.0, 16.0);
    let card_sz = vec2(170.0, 44.0);
    // Draw stacked back cards for multi-file drags
    let layers = count.min(3);
    for l in (1..layers).rev() {
        let off = vec2(l as f32 * 5.0, l as f32 * 4.0);
        let r = Rect::from_min_size(base + off, card_sz);
        painter.rect_filled(r, 9.0, pal.card.gamma_multiply(0.88));
        painter.rect_stroke(r, 9.0, Stroke::new(1.0, pal.faint.gamma_multiply(0.4)), egui::StrokeKind::Inside);
    }
    let top = Rect::from_min_size(base, card_sz);
    painter.rect_filled(top, 9.0, pal.card);
    painter.rect_stroke(top, 9.0, Stroke::new(1.5, pal.accent), egui::StrokeKind::Inside);
    icons::paint(&painter, Rect::from_center_size(pos2(top.left() + 20.0, top.center().y), vec2(18.0, 18.0)), if is_dir { Ic::Folder } else { Ic::Doc }, if is_dir { pal.folder } else { pal.accent });
    let short: String = if first_name.chars().count() > 16 { format!("{}…", first_name.chars().take(15).collect::<String>()) } else { first_name };
    painter.text(pos2(top.left() + 36.0, top.top() + 14.0), Align2::LEFT_CENTER, &short, FontId::proportional(12.5), pal.text);
    painter.text(pos2(top.left() + 36.0, top.top() + 30.0), Align2::LEFT_CENTER, if ctrl { "Copy · hover folder to cascade" } else { "Move · hover folder to cascade" }, FontId::proportional(10.0), pal.muted);
    if count > 1 {
        let badge_c = pos2(top.right() - 4.0, top.top() + 2.0);
        painter.circle_filled(badge_c, 13.0, pal.accent);
        painter.text(badge_c, Align2::CENTER_CENTER, format!("{count}"), FontId::proportional(11.5), theme::on(pal.accent));
    }
}

// ============================================================================
// 5. THROW TO TRASH (crumple into paper ball & arc into trash basket)
// ============================================================================
pub struct ThrowShot {
    pub start: Pos2,
    pub started: Instant,
    pub count: usize,
}

#[derive(Default)]
pub struct ThrowAnim {
    pub shots: Vec<ThrowShot>,
}

impl ThrowAnim {
    pub fn launch(&mut self, from: Pos2, count: usize) {
        self.shots.push(ThrowShot { start: from, started: Instant::now(), count });
    }

    pub fn draw(&mut self, ctx: &Context, pal: &Pal) {
        if self.shots.is_empty() { return; }
        let dur = 0.85f32;
        self.shots.retain(|s| s.started.elapsed().as_secs_f32() < dur);
        if self.shots.is_empty() { return; }
        ctx.request_repaint();

        let screen = ctx.content_rect();
        let target = pos2(screen.right() - 62.0, screen.bottom() - 62.0);
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("throw-trash")));

        // Draw the receiving trash bin at bottom-right
        let max_t = self.shots.iter().map(|s| s.started.elapsed().as_secs_f32() / dur).fold(0.0f32, f32::max);
        let bin_alpha = if max_t > 0.85 { ((1.0 - max_t) / 0.15).clamp(0.0, 1.0) } else { (max_t / 0.15).clamp(0.0, 1.0) };
        let sink_bump = if max_t > 0.68 && max_t < 0.86 { ((max_t - 0.68) * std::f32::consts::PI / 0.18).sin() * 6.0 } else { 0.0 };
        let bin_r = Rect::from_center_size(target + vec2(0.0, sink_bump), vec2(56.0, 56.0));
        painter.circle_filled(bin_r.center(), 30.0, pal.card.gamma_multiply(bin_alpha));
        painter.circle_stroke(bin_r.center(), 30.0, Stroke::new(2.0, pal.accent.gamma_multiply(bin_alpha)));
        icons::paint(&painter, Rect::from_center_size(bin_r.center(), vec2(26.0, 26.0)), Ic::Trash, pal.accent.gamma_multiply(bin_alpha));

        for shot in &self.shots {
            let t = (shot.started.elapsed().as_secs_f32() / dur).clamp(0.0, 1.0);
            if t < 0.28 {
                // Phase 1: crumple file card into a wrinkled paper ball
                let k = t / 0.28;
                let sz = vec2(44.0 * (1.0 - k * 0.55), 54.0 * (1.0 - k * 0.62));
                let r = Rect::from_center_size(shot.start, sz);
                let round = 4.0 + k * 14.0;
                painter.rect_filled(r, round, Color32::from_rgb(245, 240, 232));
                painter.rect_stroke(r, round, Stroke::new(1.2, pal.accent), egui::StrokeKind::Inside);
                // Crease lines appearing as it crumples
                if k > 0.3 {
                    let c = r.center();
                    painter.line_segment([c - vec2(6.0, 5.0), c + vec2(5.0, 4.0)], Stroke::new(1.0, Color32::from_black_alpha(90)));
                    painter.line_segment([c + vec2(-4.0, 6.0), c + vec2(6.0, -4.0)], Stroke::new(1.0, Color32::from_black_alpha(90)));
                }
            } else if t < 0.74 {
                // Phase 2: parabolic arc into the basket with spin
                let k = (t - 0.28) / 0.46;
                let x = shot.start.x + (target.x - shot.start.x) * k;
                let y_lin = shot.start.y + (target.y - shot.start.y) * k;
                let arc = (k * std::f32::consts::PI).sin() * 190.0;
                let p = pos2(x, y_lin - arc);
                let rad = 11.0 * (1.0 - k * 0.3);
                painter.circle_filled(p, rad, Color32::from_rgb(245, 240, 232));
                painter.circle_stroke(p, rad, Stroke::new(1.2, Color32::from_rgb(180, 172, 160)));
                let ang = k * 14.0;
                let d = vec2(ang.cos(), ang.sin()) * (rad * 0.65);
                painter.line_segment([p - d, p + d], Stroke::new(1.1, Color32::from_black_alpha(100)));
            } else {
                // Phase 3: sink splash ring!
                let k = (t - 0.74) / 0.26;
                painter.circle_stroke(target, 28.0 + k * 24.0, Stroke::new(2.0 * (1.0 - k), pal.accent.gamma_multiply(1.0 - k)));
            }
        }
    }
}

// ============================================================================
// 6. FREE UP SPACE (safe caches + heaviest items)
// ============================================================================
#[derive(Clone)]
pub struct CacheItem {
    pub name: String,
    pub desc: String,
    pub path: PathBuf,
    pub bytes: u64,
    pub files: u64,
    pub checked: bool,
}

#[derive(Clone)]
pub struct HeavyItem {
    pub path: PathBuf,
    pub bytes: u64,
    pub is_dir: bool,
}

pub struct CleanState {
    pub scanning: bool,
    pub caches: Vec<CacheItem>,
    pub heavy: Vec<HeavyItem>,
    pub rx: Option<Receiver<(Vec<CacheItem>, Vec<HeavyItem>)>>,
    pub cancel: Arc<AtomicBool>,
    pub tab: u8, // 0 = Safe caches, 1 = Heaviest items
    pub root: PathBuf,
}

pub fn start_clean_scan(root: PathBuf, notify: &Notify) -> CleanState {
    let (tx, rx) = channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let (c, n, r) = (cancel.clone(), notify.clone(), root.clone());
    std::thread::spawn(move || {
        let mut candidates: Vec<(&str, &str, PathBuf)> = vec![];
        if let Some(cache) = dirs::cache_dir() {
            candidates.push(("Thumbnails cache", "Regenerated automatically when needed", cache.join("thumbnails")));
            candidates.push(("Ri Files cache", "Cached thumbnails and previews", cache.join("ri-files")));
            candidates.push(("Shader cache", "Mesa / GPU compiled shaders", cache.join("mesa_shader_cache")));
            candidates.push(("Python pip cache", "Downloaded Python package wheels", cache.join("pip")));
            candidates.push(("npm cache", "Cached Node.js packages", cache.join("npm")));
        }
        if let Some(data) = dirs::data_local_dir() {
            candidates.push(("Trash", "Files currently waiting in the Trash", data.join("Trash/files")));
        }
        let mut caches = Vec::new();
        for (name, desc, path) in candidates {
            if c.load(Relaxed) { return; }
            if path.is_dir() {
                let (bytes, files, _) = fsx::dir_size(&path, &c);
                if bytes > 0 {
                    caches.push(CacheItem { name: name.into(), desc: desc.into(), path, bytes, files, checked: name != "Trash" });
                }
            }
        }
        caches.sort_by(|a, b| b.bytes.cmp(&a.bytes));

        // Heaviest top-level items in `root`
        let mut heavy = Vec::new();
        if let Ok(rd) = fs::read_dir(&r) {
            for e in rd.flatten() {
                if c.load(Relaxed) { return; }
                let p = e.path();
                let Ok(meta) = fs::symlink_metadata(&p) else { continue };
                if meta.file_type().is_symlink() { continue; }
                let (bytes, is_dir) = if meta.is_dir() {
                    let (b, _, _) = fsx::dir_size(&p, &c);
                    (b, true)
                } else {
                    (meta.len(), false)
                };
                if bytes > 0 { heavy.push(HeavyItem { path: p, bytes, is_dir }); }
            }
        }
        heavy.sort_by(|a, b| b.bytes.cmp(&a.bytes));
        heavy.truncate(25);
        let _ = tx.send((caches, heavy));
        n();
    });
    CleanState { scanning: true, caches: vec![], heavy: vec![], rx: Some(rx), cancel, tab: 0, root }
}

pub fn clean_ui(st: &mut CleanState, ui: &mut Ui, pal: &Pal, cmds: &mut Vec<Cmd>) -> bool {
    if let Some(rx) = &st.rx {
        if let Ok((caches, heavy)) = rx.try_recv() {
            st.caches = caches;
            st.heavy = heavy;
            st.scanning = false;
            st.rx = None;
        }
    }
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.selectable_label(st.tab == 0, RichText::new("Safe caches").semi()).clicked() { st.tab = 0; }
        if ui.selectable_label(st.tab == 1, RichText::new("Heaviest items").semi()).clicked() { st.tab = 1; }
    });
    ui.add_space(6.0);
    if st.scanning {
        ui.horizontal(|ui| { ui.spinner(); ui.label("Scanning caches and folder sizes…"); });
        ui.add_space(8.0);
        if ui.button("Cancel").clicked() { st.cancel.store(true, Relaxed); close = true; }
        return close;
    }
    if st.tab == 0 {
        if st.caches.is_empty() {
            ui.label(RichText::new("No safe caches found to clear — your system is already clean!").color(pal.muted));
        } else {
            egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                for item in &mut st.caches {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut item.checked, "");
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&item.name).semi());
                            ui.label(RichText::new(format!("{} · {} files", item.desc, item.files)).size(11.0).color(pal.muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(fsx::human_size(item.bytes)).semi().color(pal.accent));
                        });
                    });
                    ui.add_space(4.0);
                }
            });
            let sel_bytes: u64 = st.caches.iter().filter(|c| c.checked).map(|c| c.bytes).sum();
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Selected: {}", fsx::human_size(sel_bytes))).semi());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Close").clicked() { close = true; }
                    if ui.add_enabled(sel_bytes > 0, egui::Button::new(RichText::new("Clear selected").color(theme::on(pal.accent)).semi()).fill(pal.accent).corner_radius(6)).clicked() {
                        let mut freed = 0u64;
                        for c in st.caches.iter().filter(|c| c.checked) {
                            if let Ok(rd) = fs::read_dir(&c.path) {
                                for e in rd.flatten() {
                                    let p = e.path();
                                    let _ = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
                                }
                                freed += c.bytes;
                            }
                        }
                        cmds.push(Cmd::Toast(format!("Freed {} of cache space", fsx::human_size(freed))));
                        close = true;
                    }
                });
            });
        }
    } else {
        ui.label(RichText::new(format!("Largest items in {}", st.root.display())).size(12.0).color(pal.muted));
        ui.add_space(4.0);
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            let max_b = st.heavy.first().map(|h| h.bytes).unwrap_or(1).max(1);
            for h in &st.heavy {
                let name = h.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                ui.horizontal(|ui| {
                    let (ir, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                    icons::paint(ui.painter(), ir, if h.is_dir { Ic::Folder } else { Ic::Doc }, if h.is_dir { pal.folder } else { pal.muted });
                    ui.add(egui::Label::new(RichText::new(&name).semi()).truncate());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Trash").clicked() { cmds.push(Cmd::Trash(vec![h.path.clone()])); close = true; }
                        if ui.small_button("Open").clicked() {
                            cmds.push(if h.is_dir { Cmd::Go(h.path.clone()) } else { Cmd::ShowInFolder(h.path.clone()) });
                            close = true;
                        }
                        ui.label(RichText::new(fsx::human_size(h.bytes)).color(pal.accent));
                    });
                });
                let frac = (h.bytes as f32 / max_b as f32).clamp(0.02, 1.0);
                ui.add(egui::ProgressBar::new(frac).fill(pal.accent.gamma_multiply(0.75)).desired_height(4.0).corner_radius(2));
                ui.add_space(4.0);
            }
        });
        ui.add_space(6.0);
        if ui.button("Close").clicked() { close = true; }
    }
    close
}

// ============================================================================
// 7. KDE CONNECT DEVICES (send files + browse mounted SFTP)
// ============================================================================
#[derive(Clone, Debug)]
pub struct KdeDevice {
    pub id: String,
    pub name: String,
    pub mount: Option<PathBuf>,
}

pub fn scan_kde_connect() -> Vec<KdeDevice> {
    #[cfg(unix)]
    {
        let Ok(out) = std::process::Command::new("kdeconnect-cli").args(["--list-available", "--id-name-only"]).output() else { return vec![] };
        if !out.status.success() { return vec![]; }
        let uid = unsafe { libc::getuid() };
        let mut res = Vec::new();
        for line in String::from_utf8_lossy(&out.stdout).lines() {
            let Some((id, name)) = line.split_once(' ') else { continue };
            let (id, name) = (id.trim().to_string(), name.trim().to_string());
            if id.is_empty() || name.is_empty() { continue; }
            let m = PathBuf::from(format!("/run/user/{uid}/{id}"));
            let mount = if m.is_dir() { Some(m) } else { None };
            res.push(KdeDevice { id, name, mount });
        }
        res
    }
    #[cfg(not(unix))]
    { vec![] }
}

pub fn kde_connect_send(id: &str, paths: &[PathBuf]) -> Result<String, String> {
    let mut sent = 0usize;
    for p in paths {
        let o = std::process::Command::new("kdeconnect-cli").args(["-d", id, "--share"]).arg(p).output().map_err(|e| e.to_string())?;
        if !o.status.success() { return Err(String::from_utf8_lossy(&o.stderr).trim().to_string()); }
        sent += 1;
    }
    Ok(format!("Sent {sent} file(s) via KDE Connect"))
}

// ============================================================================
// 8. PATH BAR AUTOCOMPLETE
// ============================================================================
pub fn path_completions(input: &str) -> Vec<PathBuf> {
    let expanded = if let Some(rest) = input.strip_prefix('~') {
        dirs::home_dir().unwrap_or_default().join(rest.trim_start_matches('/'))
    } else {
        PathBuf::from(input)
    };
    let (dir, prefix) = if input.ends_with('/') || input.ends_with('\\') {
        (expanded, String::new())
    } else {
        let parent = expanded.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| PathBuf::from("/"));
        let pref = expanded.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        (parent, pref)
    };
    let mut out: Vec<PathBuf> = fs::read_dir(&dir).ok().into_iter().flatten().flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            (prefix.starts_with('.') || !n.starts_with('.')) && n.starts_with(&prefix) && e.file_type().map(|t| t.is_dir()).unwrap_or(false)
        })
        .map(|e| e.path()).take(8).collect();
    out.sort();
    out
}

// ============================================================================
// 9. CUSTOM FOLDER EMBLEMS
// ============================================================================
pub const EMBLEMS: &[&str] = &["star", "heart", "code", "music", "photo", "lock", "work", "bolt"];

/// Draws an emblem as shapes: fonts differ in which symbols they have, and a missing one shows as an empty box.
pub fn paint_emblem(p: &egui::Painter, r: Rect, id: &str, c: Color32) {
    use crate::icons::{self, Ic};
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let fill = |pts: &[(f32, f32)]| { p.add(egui::Shape::convex_polygon(pts.iter().map(|&(x, y)| at(x, y)).collect(), c, egui::Stroke::NONE)); };
    match id {
        "star" => icons::paint(p, r, Ic::Star, c),
        "code" => icons::paint(p, r, Ic::Code, c),
        "music" => icons::paint(p, r, Ic::Music, c),
        "photo" => icons::paint(p, r, Ic::Image, c),
        "work" => icons::paint(p, r, Ic::Archive, c),
        "heart" => {
            p.circle_filled(at(0.34, 0.38), r.width() * 0.18, c);
            p.circle_filled(at(0.66, 0.38), r.width() * 0.18, c);
            fill(&[(0.17, 0.44), (0.83, 0.44), (0.5, 0.82)]);
        }
        "lock" => {
            p.circle_stroke(at(0.5, 0.42), r.width() * 0.17, egui::Stroke::new(r.width() * 0.09, c));
            p.rect_filled(Rect::from_min_max(at(0.24, 0.46), at(0.76, 0.82)), 1.5, c);
        }
        "bolt" => { fill(&[(0.58, 0.12), (0.26, 0.56), (0.52, 0.56)]); fill(&[(0.48, 0.44), (0.74, 0.44), (0.42, 0.88)]); }
        _ => {}
    }
}
