// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Window layout: borderless window with an in-app title bar, sidebar, nav row, content card, preview, status bar, overlays.
use crate::{
    app::App,
    fsx,
    icons::{self, Ic},
    model::*,
    theme::{self, Pal, Semi},
    views::{self, ViewCtx},
};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, Context, CornerRadius, FontId, Frame, Layout, Margin, Rect, RichText, Sense, Ui};
use std::path::{Path, PathBuf};

fn icon_btn(ui: &mut Ui, ic: Ic, tip: &str, enabled: bool, active: bool, pal: &Pal) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::click());
    if active { ui.painter().rect_filled(rect, theme::RADIUS, pal.sel); } else if resp.hovered() && enabled { ui.painter().rect_filled(rect, theme::RADIUS, pal.hover); }
    let col = if !enabled { pal.faint.gamma_multiply(0.6) } else if active { pal.accent } else { pal.text };
    icons::paint(ui.painter(), Rect::from_center_size(rect.center(), vec2(16.0, 16.0)), ic, col);
    resp.on_hover_text(tip).clicked() && enabled
}

fn gap(ui: &mut Ui, w: f32) { ui.add_space(w); }

// ---------------------------------------------------------------- frame
pub fn layout(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let pal = app.pal;
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false));
    let radius = if maximized { 0 } else { theme::WINDOW_R };
    background(app, ui, radius as f32);
    window_edges(&ctx, maximized);

    egui::Panel::top("titlebar").exact_size(theme::TITLEBAR_H).frame(Frame::NONE).show_separator_line(false).show(ui, |ui| titlebar(app, ui, maximized));
    egui::Panel::bottom("status").exact_size(30.0).frame(Frame::new().inner_margin(Margin::symmetric(16, 0))).show_separator_line(false).show(ui, |ui| status_bar(app, ui));
    if app.show_sidebar {
        let r = egui::Panel::left("sidebar").resizable(true).default_size(app.cfg.sidebar_w).size_range(160.0..=380.0).frame(Frame::new().inner_margin(Margin { left: 8, right: 4, top: 2, bottom: 6 })).show_separator_line(false).show(ui, |ui| {
            if app.pal.glass { crate::glass::panel(ui.painter(), ui.max_rect().expand2(vec2(2.0, 0.0)), 10.0, &app.pal, app.pal.surface); }
            sidebar(app, ui)
        });
        crate::welcome::mark(&ctx, crate::welcome::PLACES, r.response.rect);
        let w = r.response.rect.width();
        if (w - app.cfg.sidebar_w).abs() > 1.0 { app.cfg.sidebar_w = w; app.cfg_dirty = true; }
    }
    if app.cfg.preview_pane {
        let pw = app.cfg.preview_w.clamp(220.0, 900.0);
        let mut new_w = None;
        egui::Panel::right("preview").resizable(false).exact_size(pw).frame(Frame::new().inner_margin(Margin { left: 0, right: 8, top: 0, bottom: 8 })).show_separator_line(false).show(ui, |ui| {
            let full = ui.max_rect();
            // own drag handle on the panel's left edge (inside the panel, so no content can cover it)
            let grip = Rect::from_min_max(full.left_top(), pos2(full.left() + 10.0, full.bottom()));
            let gr = ui.interact(grip, egui::Id::new("preview-grip"), Sense::drag());
            if gr.hovered() || gr.dragged() { ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal); }
            if gr.dragged() { new_w = Some((pw - gr.drag_delta().x).clamp(220.0, 900.0)); }
            let card = Rect::from_min_max(pos2(full.left() + 6.0, full.top()), full.right_bottom());
            crate::glass::panel(ui.painter(), card, 10.0, &pal, pal.content);
            if gr.hovered() || gr.dragged() { ui.painter().rect_filled(Rect::from_min_size(pos2(full.left() + 1.0, full.center().y - 20.0), vec2(3.0, 40.0)), 1.5, pal.accent); }
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(card.shrink(14.0)).layout(Layout::top_down(Align::Min)));
            preview_pane(app, &mut c);
        });
        if let Some(w) = new_w { app.cfg.preview_w = w; app.cfg_dirty = true; }
    }
    if app.drawer.open {
        let cur_dir = app.panes[app.focus].tab().path.clone();
        let h = if app.drawer.items.is_empty() { 44.0 } else { 86.0 };
        egui::Panel::bottom("drawer").exact_size(h).frame(Frame::new().inner_margin(Margin { left: 10, right: 10, top: 4, bottom: 4 })).show_separator_line(false).show(ui, |ui| {
            crate::extras::drawer_ui(&mut app.drawer, &cur_dir, ui, &pal, &mut app.cmds);
        });
    }
    egui::CentralPanel::default().frame(Frame::NONE).show(ui, |ui| {
        let full = ui.available_rect_before_wrap();
        let draw_pane = |app: &mut App, ui: &mut Ui, r: Rect, pi: usize| {
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(Layout::top_down(Align::Min)));
            child.set_clip_rect(r);
            pane_ui(app, &mut child, pi);
        };
        match app.cfg.pane_layout.as_str() {
            "two_cols" => {
                let half = (full.width() - 4.0) / 2.0;
                for pi in 0..2 {
                    let r = Rect::from_min_size(pos2(full.left() + pi as f32 * (half + 4.0), full.top()), vec2(half, full.height()));
                    draw_pane(app, ui, r, pi);
                }
            }
            "two_rows" => {
                let half = (full.height() - 4.0) / 2.0;
                for pi in 0..2 {
                    let r = Rect::from_min_size(pos2(full.left(), full.top() + pi as f32 * (half + 4.0)), vec2(full.width(), half));
                    draw_pane(app, ui, r, pi);
                }
            }
            "three" => {
                let hw = (full.width() - 4.0) / 2.0;
                let hh = (full.height() - 4.0) / 2.0;
                draw_pane(app, ui, Rect::from_min_size(full.left_top(), vec2(hw, full.height())), 0);
                draw_pane(app, ui, Rect::from_min_size(pos2(full.left() + hw + 4.0, full.top()), vec2(hw, hh)), 1);
                draw_pane(app, ui, Rect::from_min_size(pos2(full.left() + hw + 4.0, full.top() + hh + 4.0), vec2(hw, hh)), 2);
            }
            "four" => {
                let hw = (full.width() - 4.0) / 2.0;
                let hh = (full.height() - 4.0) / 2.0;
                for pi in 0..4 {
                    let col = (pi % 2) as f32;
                    let row = (pi / 2) as f32;
                    let r = Rect::from_min_size(pos2(full.left() + col * (hw + 4.0), full.top() + row * (hh + 4.0)), vec2(hw, hh));
                    draw_pane(app, ui, r, pi);
                }
            }
            _ => {
                if app.cfg.split {
                    let half = (full.width() - 4.0) / 2.0;
                    for pi in 0..2 {
                        let r = Rect::from_min_size(pos2(full.left() + pi as f32 * (half + 4.0), full.top()), vec2(half, full.height()));
                        draw_pane(app, ui, r, pi);
                    }
                } else {
                    pane_ui(app, ui, 0);
                }
            }
        }
    });
}

/// The colour mix behind everything, eased towards its target, with the orbs the glass panes bend.
fn background(app: &mut App, ui: &mut Ui, radius: f32) {
    let ctx = ui.ctx().clone();
    let (now, dt) = ctx.input(|i| (i.time, i.stable_dt.min(0.1)));
    let (mut grid, mut lead) = (theme::grid(&app.cfg, app.pal.light, now), theme::leading(&app.cfg, now));
    if let Some((old, old_lead)) = app.bg {
        let k = 1.0 - (-dt * 7.0).exp();
        let mut moving = false;
        let mut ease = |to: &mut [f32; 3], from: [f32; 3]| for c in 0..3 { if (to[c] - from[c]).abs() > 0.8 { to[c] = from[c] + (to[c] - from[c]) * k; moving = true; } };
        for r in 0..3 { for c in 0..3 { ease(&mut grid[r][c], old[r][c]); } }
        for i in 0..2 { ease(&mut lead[i], old_lead[i]); }
        if moving { ctx.request_repaint(); }
    }
    app.bg = Some((grid, lead));
    let alpha = app.cfg.window_opacity.clamp(0.4, 1.0);
    theme::background(ui.painter(), ctx.content_rect(), radius, &grid, alpha);
    if !app.cfg.bg_image.is_empty() {
        let need_load = app.bg_tex.as_ref().map(|(p, _)| p != &app.cfg.bg_image).unwrap_or(true);
        if need_load {
            let tex = image::open(&app.cfg.bg_image).ok().map(|im| {
                let im = im.thumbnail(1920, 1080).to_rgba8();
                let ci = egui::ColorImage::from_rgba_unmultiplied([im.width() as usize, im.height() as usize], im.as_raw());
                ctx.load_texture("bg-image", ci, egui::TextureOptions::LINEAR)
            });
            app.bg_tex = Some((app.cfg.bg_image.clone(), tex));
        }
        if let Some((_, Some(tex))) = &app.bg_tex {
            let a = (app.cfg.bg_image_opacity.clamp(0.05, 1.0) * alpha * 255.0) as u8;
            ui.painter().image(tex.id(), ctx.content_rect(), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::from_white_alpha(a));
        }
    }
    if app.pal.glass { theme::orbs(ui.painter(), ctx.content_rect(), lead, app.pal.light, alpha); }
    // the slow fade needs only a few frames a second, and none while the window is in the background
    if app.cfg.bg_fade && ctx.input(|i| i.viewport().focused.unwrap_or(true)) { ctx.request_repaint_after(std::time::Duration::from_millis(66)); }
}

/// Resize handles for the borderless window.
fn window_edges(ctx: &Context, maximized: bool) {
    if maximized { return; }
    let Some(p) = ctx.input(|i| i.pointer.hover_pos()) else { return };
    let r = ctx.content_rect();
    let m = 5.0;
    let (l, rt, t, b) = (p.x - r.left() < m, r.right() - p.x < m, p.y - r.top() < m, r.bottom() - p.y < m);
    use egui::{CursorIcon as C, ResizeDirection as D};
    let (dir, cur) = match (l, rt, t, b) {
        (true, _, true, _) => (D::NorthWest, C::ResizeNwSe), (_, true, true, _) => (D::NorthEast, C::ResizeNeSw),
        (true, _, _, true) => (D::SouthWest, C::ResizeNeSw), (_, true, _, true) => (D::SouthEast, C::ResizeNwSe),
        (true, ..) => (D::West, C::ResizeHorizontal), (_, true, ..) => (D::East, C::ResizeHorizontal),
        (_, _, true, _) => (D::North, C::ResizeVertical), (_, _, _, true) => (D::South, C::ResizeVertical), _ => return,
    };
    ctx.set_cursor_icon(cur);
    if ctx.input(|i| i.pointer.primary_pressed()) { ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir)); }
}

// ---------------------------------------------------------------- title bar
fn titlebar(app: &mut App, ui: &mut Ui, maximized: bool) {
    let ctx = ui.ctx().clone();
    let pal = app.pal;
    let rect = ui.max_rect();
    let drag = ui.interact(rect, egui::Id::new("titlebar-drag"), Sense::click_and_drag());
    if drag.drag_started_by(egui::PointerButton::Primary) { ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag); }
    if drag.double_clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized)); }

    // window controls (right)
    let r = if maximized { 0 } else { theme::WINDOW_R };
    let mut x = rect.right();
    for (i, kind) in [2u8, 1, 0].into_iter().enumerate() {
        let _ = i;
        let br = Rect::from_min_size(pos2(x - 46.0, rect.top()), vec2(46.0, rect.height()));
        x -= 46.0;
        let resp = ui.interact(br, egui::Id::new(("winctl", kind)), Sense::click());
        if resp.hovered() {
            let (fill, round) = if kind == 2 { (Color32::from_rgb(196, 43, 28), CornerRadius { nw: 0, ne: r, sw: 0, se: 0 }) } else { (pal.hover, CornerRadius::ZERO) };
            ui.painter().rect_filled(br, round, fill);
        }
        let c = br.center();
        let col = if kind == 2 && resp.hovered() { Color32::WHITE } else { pal.text };
        let st = egui::Stroke::new(1.2, col);
        let p = ui.painter();
        match kind {
            0 => { p.line_segment([c + vec2(-5.0, 0.5), c + vec2(5.0, 0.5)], st); }
            1 => { if maximized { p.rect_stroke(Rect::from_center_size(c + vec2(-1.0, 1.0), vec2(8.0, 8.0)), 1.5, st, egui::StrokeKind::Middle); p.line_segment([c + vec2(-1.0, -4.5), c + vec2(4.5, -4.5)], st); p.line_segment([c + vec2(4.5, -4.5), c + vec2(4.5, 2.0)], st); } else { p.rect_stroke(Rect::from_center_size(c, vec2(9.0, 9.0)), 1.5, st, egui::StrokeKind::Middle); } }
            _ => { p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], st); p.line_segment([c + vec2(5.0, -5.0), c + vec2(-5.0, 5.0)], st); }
        }
        if resp.clicked() {
            match kind { 0 => ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true)), 1 => ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized)), _ => ctx.send_viewport_cmd(egui::ViewportCommand::Close) }
        }
    }
    let mut right_edge = x - 8.0;
    let pill_w = 300.0;
    let n_tabs = app.panes[0].tabs.len() as f32;
    // full bar only if the tabs fit left of the centred pill; otherwise a magnifier button
    let show_pill = !app.cfg.split && (right_edge - rect.left() - 60.0 - pill_w) / 2.0 - 20.0 > 48.0 + n_tabs * 38.0 + 40.0;
    if !show_pill {
        // narrow window: search collapses to a magnifier button beside the window controls
        let br = Rect::from_min_max(pos2(right_edge - 32.0, rect.top() + 4.0), pos2(right_edge, rect.bottom() - 4.0));
        let mut b = ui.new_child(egui::UiBuilder::new().max_rect(br).layout(Layout::left_to_right(Align::Center)));
        crate::welcome::mark(&ctx, crate::welcome::SEARCH, br);
        if icon_btn(&mut b, Ic::Search, "Search or run a command (Ctrl+K)", true, false, &pal) { app.cmds.push(Cmd::Palette); }
        right_edge -= 36.0;
    }

    // left: sidebar toggle, tabs
    let split = app.cfg.split;
    let sidebar = app.show_sidebar;
    let mut left = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(rect.left() + 10.0, rect.top() + 4.0), pos2(right_edge, rect.bottom() - 4.0))).layout(Layout::left_to_right(Align::Center)));
    left.spacing_mut().item_spacing.x = 4.0;
    if icon_btn(&mut left, Ic::Sidebar, "Toggle sidebar (Ctrl+B)", true, sidebar, &pal) { app.cmds.push(Cmd::ToggleSidebar); }
    gap(&mut left, 4.0);
    let width = right_edge - rect.left() - 60.0;
    if split {
        left.label(RichText::new("Ri Files").semi().size(14.0).color(pal.muted));
    } else {
        let tabs_w = if show_pill { (width - pill_w) / 2.0 - 20.0 } else { width - 10.0 };
        tab_strip(app, &mut left, 0, tabs_w.max(160.0));    }
    if show_pill {
        let pr = Rect::from_center_size(pos2(rect.center().x, rect.center().y), vec2(pill_w, 28.0));
        crate::welcome::mark(&ctx, crate::welcome::SEARCH, pr);
        let resp = ui.interact(pr, egui::Id::new("palette-pill"), Sense::click());
        ui.painter().rect_filled(pr, theme::RADIUS, if resp.hovered() { pal.hover } else { pal.surface });
        icons::paint(ui.painter(), Rect::from_center_size(pr.left_center() + vec2(16.0, 0.0), vec2(13.0, 13.0)), Ic::Search, pal.faint);
        ui.painter().text(pr.left_center() + vec2(30.0, 0.0), Align2::LEFT_CENTER, "Search or run a command", FontId::proportional(13.0), pal.muted);
        ui.painter().text(pr.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, "Ctrl+K", FontId::proportional(11.5), pal.faint);
        if resp.clicked() { app.cmds.push(Cmd::Palette); }
    }
}

/// Tab chips for one pane. Active tab is a soft raised chip; no outlines.
fn tab_strip(app: &mut App, ui: &mut Ui, pi: usize, max_w: f32) {
    let pal = app.pal;
    let focused = app.focus == pi;
    let split = app.cfg.split;
    let App { panes, cmds, cfg, icons, .. } = app;
    let pane = &mut panes[pi];
    let n = pane.tabs.len();
    // shrink tabs to fit (incl. 4px gaps) so they never run under the search pill
    let w = ((max_w - 40.0 - 4.0 * n as f32) / n as f32).clamp(34.0, 210.0);
    for i in 0..n {
        let t = &pane.tabs[i];
        let (r, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
        let active = i == pane.active;
        if active { ui.painter().rect_filled(r, theme::RADIUS, pal.sel); } else if resp.hovered() { ui.painter().rect_filled(r, theme::RADIUS, pal.hover); }
        if resp.dnd_hover_payload::<DragPaths>().is_some() { ui.painter().rect_filled(r, theme::RADIUS, pal.accent.gamma_multiply(0.30)); }
        let ic_col = icons::folder_color(cfg, &t.path).unwrap_or(if active && (focused || !split) { pal.accent } else { pal.muted });
        let ir = Rect::from_center_size(pos2(r.left() + 17.0, r.center().y), vec2(16.0, 16.0));
        let themed = if is_special(&t.path) { None } else { icons.folder(ui.ctx(), &t.path, cfg.folder_colors.get(t.path.to_string_lossy().as_ref()).map(|s| s.as_str()), 16.0 * ui.ctx().pixels_per_point()) };
        match themed {
            Some(tex) => { ui.painter().image(tex.id(), ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), if active { Color32::WHITE } else { Color32::from_white_alpha(190) }); }
            None => icons::paint(ui.painter(), ir, if is_trash(&t.path) { Ic::Trash } else { Ic::Folder }, ic_col),
        }
        ui.painter().with_clip_rect(Rect::from_min_max(pos2(r.left() + 30.0, r.top()), pos2(r.right() - 26.0, r.bottom()))).text(pos2(r.left() + 30.0, r.center().y), Align2::LEFT_CENTER, crate::rtl::display(&t.title()), FontId::proportional(13.5), if active { pal.text } else { pal.muted });
        if resp.clicked() { cmds.push(Cmd::SelectTab(pi, i)); }
        if resp.middle_clicked() { cmds.push(Cmd::CloseTab(pi, i)); }
        if let Some(p) = resp.dnd_release_payload::<DragPaths>() { if !is_special(&t.path) { cmds.push(Cmd::Drop(p.0.clone(), t.path.clone(), ui.input(|i| i.modifiers.ctrl))); } }
        if n > 1 || pi == 1 {
            let cr = Rect::from_center_size(pos2(r.right() - 15.0, r.center().y), vec2(18.0, 18.0));
            let cresp = ui.interact(cr, egui::Id::new(("tabclose", pi, i)), Sense::click());
            if cresp.hovered() { ui.painter().rect_filled(cr, 5, pal.press); }
            icons::paint(ui.painter(), cr.shrink(5.0), Ic::Close, if cresp.hovered() { pal.text } else { pal.faint });
            if cresp.clicked() { cmds.push(Cmd::CloseTab(pi, i)); }
        }
        let p = t.path.clone();
        resp.context_menu(|ui| {
            views::flat_menu(ui);
            if views::item(ui, "New tab", "Ctrl+T") { cmds.push(Cmd::NewTab(p.clone())); }
            if views::item(ui, "Duplicate tab", "") { cmds.push(Cmd::FocusPane(pi)); cmds.push(Cmd::OpenNewTab(p.clone())); }
            if views::item(ui, "Close tab", "Ctrl+W") { cmds.push(Cmd::CloseTab(pi, i)); }
        });
    }
    if icon_btn(ui, Ic::Plus, "New tab (Ctrl+T)", true, false, &pal) { cmds.push(Cmd::FocusPane(pi)); cmds.push(Cmd::NewTab(pane.tab().path.clone())); }
}

// ---------------------------------------------------------------- panes
fn crumbs(path: &Path) -> Vec<(String, PathBuf)> {
    if is_trash(path) { return vec![("Trash".into(), path.to_path_buf())]; }
    if is_computer(path) { return vec![("This PC".into(), path.to_path_buf())]; }
    if is_recent(path) { return vec![(if path.to_str() == Some(crate::recent::FILES) { "Recent files" } else { "Recent folders" }.into(), path.to_path_buf())]; }
    let mut out = vec![];
    let (base, inner) = match crate::archive::split(path) { Some((a, i)) => (a, Some(i)), None => (path.to_path_buf(), None) };
    let home = dirs::home_dir();
    let mut acc = PathBuf::new();
    let mut skip_to_home = false;
    if let Some(h) = &home { if base.starts_with(h) { acc = h.clone(); out.push(("Home".to_string(), h.clone())); skip_to_home = true; } }
    // the root of an absolute path: "/" on Unix, "C:\\" on Windows
    let root: PathBuf = { let r: PathBuf = base.components().take_while(|c| matches!(c, std::path::Component::Prefix(_) | std::path::Component::RootDir)).collect(); if r.as_os_str().is_empty() { PathBuf::from("/") } else { r } };
    if !skip_to_home { out.push((if cfg!(windows) { root.to_string_lossy().trim_end_matches('\\').to_string() } else { "/".to_string() }, root.clone())); acc = root.clone(); }
    let rel: PathBuf = if skip_to_home { base.strip_prefix(home.as_ref().unwrap()).unwrap().to_path_buf() } else { base.strip_prefix(&root).unwrap_or(&base).to_path_buf() };
    for c in rel.components() { acc.push(c); out.push((c.as_os_str().to_string_lossy().into_owned(), acc.clone())); }
    if let Some(i) = inner {
        if let Some(last) = out.last_mut() { last.1 = crate::archive::join(&base, ""); }
        let mut cur = String::new();
        for part in i.split('/').filter(|s| !s.is_empty()) { if !cur.is_empty() { cur.push('/'); } cur.push_str(part); out.push((part.to_string(), crate::archive::join(&base, &cur))); }
    }
    out
}

struct Flags { can_undo: bool, can_redo: bool, split: bool, preview: bool, drawer_open: bool, drawer_count: usize }

fn pane_ui(app: &mut App, ui: &mut Ui, pi: usize) {
    let flags = Flags { can_undo: !app.undo.is_empty(), can_redo: !app.redo.is_empty(), split: app.visible_panes() > 1, preview: app.cfg.preview_pane, drawer_open: app.drawer.open, drawer_count: app.drawer.items.len() };
    if flags.split { let w = ui.max_rect().width(); ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(ui.max_rect().min + vec2(8.0, 2.0), vec2(w - 16.0, 34.0))).layout(Layout::left_to_right(Align::Center)), |ui| { ui.spacing_mut().item_spacing.x = 4.0; tab_strip(app, ui, pi, w - 24.0); }); ui.add_space(2.0); }
    let App { cfg, panes, thumbs, cmds, apps, notify, cut_set, clip, pal, focus, rename, icons, cascade, folder_peek, kde_devices, .. } = app;
    let pal = *pal;
    let rect = ui.max_rect();
    if ui.input(|i| i.pointer.any_pressed()) && ui.input(|i| i.pointer.interact_pos()).map(|p| rect.contains(p)).unwrap_or(false) && *focus != pi { cmds.push(Cmd::FocusPane(pi)); }
    let focused = *focus == pi;
    let pane = &mut panes[pi];
    let active = pane.active.min(pane.tabs.len() - 1);
    let tab = &mut pane.tabs[active];

    // ---- nav row ----
    ui.scope_builder(egui::UiBuilder::new().max_rect(Rect::from_min_size(ui.cursor().min + vec2(6.0, 0.0), vec2(rect.width() - 14.0, 36.0))).layout(Layout::left_to_right(Align::Center)), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if icon_btn(ui, Ic::Back, "Back (Alt+Left)", !tab.back.is_empty(), false, &pal) { cmds.push(Cmd::FocusPane(pi)); cmds.push(Cmd::Back); }
        if icon_btn(ui, Ic::Forward, "Forward (Alt+Right)", !tab.fwd.is_empty(), false, &pal) { cmds.push(Cmd::FocusPane(pi)); cmds.push(Cmd::Forward); }
        if icon_btn(ui, Ic::Up, "Up (Alt+Up)", !is_special(&tab.path), false, &pal) { cmds.push(Cmd::FocusPane(pi)); cmds.push(Cmd::Up); }
        if icon_btn(ui, Ic::Refresh, "Refresh (F5)", true, false, &pal) { cmds.push(Cmd::FocusPane(pi)); cmds.push(Cmd::Refresh); }
        ui.add_space(6.0);
        let filter_w = if rect.width() > 760.0 { 190.0 } else { 120.0 };
        let pill_w = (ui.available_width() - filter_w - 44.0).max(100.0);
        crate::welcome::mark(ui.ctx(), crate::welcome::PATH, Rect::from_min_size(pos2(ui.cursor().left(), ui.max_rect().top() + 2.0), vec2(pill_w, 32.0)));
        breadcrumb(ui, tab, pill_w, pi, &pal, cmds);
        ui.add_space(4.0);
        Frame::new().fill(pal.surface).corner_radius(theme::RADIUS).inner_margin(Margin::symmetric(10, 0)).show(ui, |ui| {
            ui.set_height(32.0);
            ui.horizontal_centered(|ui| {
                let (ir, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                icons::paint(ui.painter(), ir, Ic::Search, pal.faint);
                let r = { let id = ui.make_persistent_id(("filter", pi)); let o = crate::rtl::EditOpts::new(ui, filter_w - 40.0).hint("Filter").frame(false); crate::rtl::edit(ui, id, &mut tab.filter, &o).response };
                if tab.focus_filter { r.request_focus(); tab.focus_filter = false; }
                if r.changed() { tab.rebuild_view(cfg); }
            });
        });
        if icon_btn(ui, Ic::Eye, "Search subfolders (Ctrl+Shift+F)", true, tab.search.is_some(), &pal) { cmds.push(Cmd::FocusPane(pi)); cmds.push(Cmd::StartSearch); }
    });
    ui.add_space(2.0);

    // ---- content card ----
    let full = ui.available_rect_before_wrap();
    let card = Rect::from_min_max(pos2(full.left() + 4.0, full.top()), pos2(full.right() - 8.0, full.bottom() - 4.0));
    crate::glass::panel(ui.painter(), card, 10.0, &pal, pal.content);
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(card).layout(Layout::top_down(Align::Min)));
    c.set_clip_rect(card);
    if focused || !flags.split {
        let bar = Rect::from_min_size(card.min + vec2(8.0, 6.0), vec2(card.width() - 16.0, 36.0));
        crate::welcome::mark(c.ctx(), crate::welcome::ACTIONS, bar);
        c.scope_builder(egui::UiBuilder::new().max_rect(bar).layout(Layout::left_to_right(Align::Center)), |ui| action_row(ui, tab, &pal, cmds, &flags, cfg));
    }
    c.add_space(8.0);
    if let Some(s) = &tab.search {
        Frame::new().fill(pal.surface).corner_radius(theme::RADIUS).inner_margin(Margin::symmetric(12, 5)).outer_margin(Margin::symmetric(10, 0)).show(&mut c, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if s.running { ui.spinner(); }
                ui.label(RichText::new(format!("{} {} “{}” · {} found", if s.running { "Searching" } else { "Results for" }, if s.content { "contents for" } else { "names" }, s.text, tab.entries.len())).color(pal.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| { if ui.small_button("Close search").clicked() { cmds.push(Cmd::FocusPane(pi)); cmds.push(Cmd::CloseSearch); } });
            });
        });
    }
    if tab.loading && tab.entries.is_empty() { c.ctx().request_repaint_after(std::time::Duration::from_millis(60)); }
    let area = c.available_rect_before_wrap();
    crate::welcome::mark(c.ctx(), crate::welcome::FILES, area);
    let mut vui = c.new_child(egui::UiBuilder::new().max_rect(area.shrink2(vec2(6.0, 0.0))).layout(Layout::top_down(Align::Min)));
    vui.set_clip_rect(area);
    let can_paste = clip.is_some() || true;
    let mut vc = ViewCtx { pal: &pal, cfg, cmds, thumbs, cut: cut_set, can_paste, pane: pi, focused, apps, notify, pinned: &cfg.pinned, rename, icons, cascade, folder_peek, kde_devices };
    tab.step_h = 0; tab.step_v = 1;
    match tab.mode {
        ViewMode::Grid => { let icon = vc.cfg.icon_size.clamp(48.0, 192.0); let cols = (((area.width() - 12.0) / (icon + 28.0)).floor() as isize).max(1); tab.step_v = cols; tab.step_h = 1; }
        ViewMode::Photos => { tab.step_v = views::photo_cols(area.width() - 12.0, vc.cfg.icon_size.clamp(48.0, 192.0)) as isize; tab.step_h = 1; }
        ViewMode::List => { let per = (((area.height() - 14.0) / 26.0).floor() as isize).max(1); tab.step_h = per; }
        _ => {}
    }
    views::show(&mut vui, tab, &mut vc);
    if tab.loading && tab.entries.is_empty() { vui.painter().text(area.center(), Align2::CENTER_CENTER, "Loading…", FontId::proportional(14.0), pal.muted); }
}

/// The row of file actions that sits on top of the content card.
fn action_row(ui: &mut Ui, tab: &Tab, pal: &Pal, cmds: &mut Vec<Cmd>, f: &Flags, cfg: &crate::config::Config) {
    let has_sel = !tab.selected.is_empty();
    let in_trash = is_trash(&tab.path);
    let ro = is_special(&tab.path) || crate::archive::split(&tab.path).is_some();
    let compact = ui.available_width() < 700.0;
    ui.spacing_mut().item_spacing.x = 2.0;
    let tb = |id: &str| !cfg.hidden_ui.iter().any(|h| h == id);
    if tb("new") { ui.add_enabled_ui(!ro, |ui| {
        views::flat_menu(ui);
        ui.menu_button(RichText::new("+  New").size(13.5), |ui| {
            views::flat_menu(ui);
            if views::item(ui, "Folder", "Ctrl+Shift+N") { cmds.push(Cmd::NewFolder); }
            if views::item(ui, "Empty file", "") { cmds.push(Cmd::NewFile); }
        });
    }); }
    ui.add_space(6.0);
    if tb("cut") && icon_btn(ui, Ic::Cut, "Cut (Ctrl+X)", has_sel && !in_trash, false, pal) { cmds.push(Cmd::Cut); }
    if tb("copy") && icon_btn(ui, Ic::Copy, "Copy (Ctrl+C)", has_sel && !in_trash, false, pal) { cmds.push(Cmd::Copy); }
    if tb("paste") && icon_btn(ui, Ic::Paste, "Paste (Ctrl+V)", !ro, false, pal) { cmds.push(Cmd::Paste); }
    if tb("rename") && icon_btn(ui, Ic::Rename, "Rename (F2)", has_sel && !in_trash, false, pal) { cmds.push(Cmd::OpenSelectedRename); }
    if tb("trash") && icon_btn(ui, Ic::Trash, "Move to Trash (Del)", has_sel, false, pal) { cmds.push(Cmd::TrashSelected); }
    ui.add_space(4.0);
    if compact {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            views::flat_menu(ui);
            ui.menu_button(RichText::new("View").size(13.5), |ui| {
                views::flat_menu(ui);
                for (m, n) in [(ViewMode::Details, "Details"), (ViewMode::Grid, "Grid"), (ViewMode::List, "List"), (ViewMode::Columns, "Columns"), (ViewMode::Photos, "Photos")] { if views::item(ui, &format!("{}{}", if tab.mode == m { "> " } else { "    " }, n), "") { cmds.push(Cmd::SetView(m)); } }
                views::view_toggles(ui, cfg, cmds);
                ui.add_space(5.0);
                for (k, n) in [(fsx::SortKey::Name, "Sort by name"), (fsx::SortKey::Modified, "Sort by date"), (fsx::SortKey::Size, "Sort by size"), (fsx::SortKey::Kind, "Sort by type")] { if views::item(ui, n, "") { cmds.push(Cmd::SetSort(k)); } }
                ui.add_space(5.0);
                if f.can_undo && views::item(ui, "Undo", "Ctrl+Z") { cmds.push(Cmd::Undo); }
                if f.can_redo && views::item(ui, "Redo", "Ctrl+Y") { cmds.push(Cmd::Redo); }
                if views::item(ui, "Batch rename…", "Ctrl+M") { cmds.push(Cmd::BatchRename); }
                if views::item(ui, "Toggle preview pane", "F11") { cmds.push(Cmd::TogglePreview); }
                if views::item(ui, "Toggle split view", "Ctrl+Shift+D") { cmds.push(Cmd::ToggleSplit); }
                if views::item(ui, "Open terminal here", "") { cmds.push(Cmd::OpenTerminal(tab.path.clone())); }
            });
        });
        return;
    }
    if tb("more") { ui.add_enabled_ui(!in_trash, |ui| {
        views::flat_menu(ui);
        ui.menu_button(RichText::new("More").size(13.5), |ui| {
            views::flat_menu(ui);
            // in the one selected folder, else in the folder on screen
            let here = match tab.selection().as_slice() { [p] if p.is_dir() => p.clone(), _ => tab.path.clone() };
            if views::item(ui, "Open terminal here", "") { cmds.push(Cmd::OpenTerminal(here)); }
            if !has_sel { return; }
            if views::item(ui, "Batch rename…", "Ctrl+M") { cmds.push(Cmd::BatchRename); }
            ui.menu_button("Compress", |ui| {
                views::flat_menu(ui);
                if views::item(ui, "ZIP", "") { cmds.push(Cmd::Compress(crate::archive::Format::Zip)); }
                if views::item(ui, "tar.gz", "") { cmds.push(Cmd::Compress(crate::archive::Format::TarGz)); }
                if views::item(ui, "7z", "") { cmds.push(Cmd::Compress(crate::archive::Format::SevenZ)); }
            });
            if views::item(ui, "Extract here", "") { cmds.push(Cmd::ExtractHere); }
            if views::item(ui, "Convert images…", "Ctrl+Shift+E") { cmds.push(Cmd::Convert); }
            if views::item(ui, "Select by pattern…", "") { cmds.push(Cmd::SelectPattern); }
            if views::item(ui, "Properties", "Alt+Enter") { cmds.push(Cmd::PropertiesSelected); }
        });
    }); }
    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        if tb("preview") && icon_btn(ui, Ic::Preview, "Preview pane (F11)", true, f.preview, pal) { cmds.push(Cmd::TogglePreview); }
        if tb("split") {
            views::flat_menu(ui);
            let lay_label = match cfg.pane_layout.as_str() {
                "two_cols" => "2 Cols",
                "two_rows" => "2 Rows",
                "three" => "3 Panes",
                "four" => "4 Panes",
                _ => "Panes",
            };
            ui.menu_button(RichText::new(lay_label).size(13.0).color(if f.split { pal.accent } else { pal.text }), |ui| {
                views::flat_menu(ui);
                for (k, n) in [("single", "1 Pane"), ("two_cols", "2 Columns"), ("two_rows", "2 Rows"), ("three", "3 Panes"), ("four", "4 Panes (2×2)")] {
                    if views::item(ui, &format!("{}{}", if cfg.pane_layout == k { "> " } else { "    " }, n), "") { cmds.push(Cmd::SetPaneLayout(k.into())); }
                }
                ui.add_space(4.0);
                if views::item(ui, "Save current layout…", "") { cmds.push(Cmd::SaveLayout); }
                for name in cfg.saved_layouts.keys() {
                    if views::item(ui, &format!("Load: {name}"), "") { cmds.push(Cmd::LoadLayout(name.clone())); }
                }
            });
        }
        {
            let d_label = if f.drawer_count > 0 { format!("Drawer ({})", f.drawer_count) } else { "Drawer".into() };
            let dr = ui.add(egui::Button::new(RichText::new(d_label).size(13.0).color(if f.drawer_open { pal.accent } else { pal.text })).frame(false));
            if dr.dnd_hover_payload::<DragPaths>().is_some() {
                ui.painter().rect_filled(dr.rect, 6.0, pal.accent.gamma_multiply(0.28));
            }
            if let Some(dp) = dr.dnd_release_payload::<DragPaths>() { cmds.push(Cmd::AddToDrawer(dp.0.clone())); }
            if dr.on_hover_text("File Drawer — gather files across folders").clicked() { cmds.push(Cmd::ToggleDrawer); }
        }
        ui.add_space(6.0);
        views::flat_menu(ui);
        if tb("view") { ui.menu_button(RichText::new("View").size(13.5), |ui| {
            views::flat_menu(ui);
            for (m, n, k) in [(ViewMode::Details, "Details", "Ctrl+1"), (ViewMode::Grid, "Grid", "Ctrl+2"), (ViewMode::List, "List", "Ctrl+3"), (ViewMode::Columns, "Columns", "Ctrl+4"), (ViewMode::Photos, "Photos", "Ctrl+5")] {
                if views::item(ui, &format!("{}{}", if tab.mode == m { "> " } else { "    " }, n), k) { cmds.push(Cmd::SetView(m)); }
            }
            views::view_toggles(ui, cfg, cmds);
        }); }
        views::flat_menu(ui);
        if tb("sort") { ui.menu_button(RichText::new("Sort").size(13.5), |ui| {
            views::flat_menu(ui);
            for (k, n) in [(fsx::SortKey::Name, "Name"), (fsx::SortKey::Modified, "Date modified"), (fsx::SortKey::Size, "Size"), (fsx::SortKey::Kind, "Type")] { if views::item(ui, &format!("{}{}", if tab.sort_key == k { "> " } else { "    " }, n), "") { cmds.push(Cmd::SetSort(k)); } }
            ui.add_space(5.0);
            if views::item(ui, if tab.sort_asc { "Descending" } else { "Ascending" }, "") { cmds.push(Cmd::ToggleSortDir); }
            if views::item(ui, "Calculate folder sizes", "") { cmds.push(Cmd::FolderSizes); }
            if views::item(ui, "Analyze disk usage…", "") { cmds.push(Cmd::DiskUsage(tab.path.clone())); }
        }); }
        let _ = cfg;
        // undo/redo only take room when there is something to undo or redo
        if f.can_redo && icon_btn(ui, Ic::Redo, "Redo (Ctrl+Y)", true, false, pal) { cmds.push(Cmd::Redo); }
        if f.can_undo && icon_btn(ui, Ic::Undo, "Undo (Ctrl+Z)", true, false, pal) { cmds.push(Cmd::Undo); }
    });
}

/// What the path bar shows and copies: real paths as-is, special places by name, archive contents as "file.zip/inner".
fn display_path(p: &Path) -> String {
    if is_trash(p) { return "Trash".into(); }
    if is_computer(p) { return "This PC".into(); }
    if is_recent(p) { return if p.to_str() == Some(crate::recent::FILES) { "Recent files" } else { "Recent folders" }.into(); }
    p.to_string_lossy().replacen("!/", "/", 1).trim_end_matches('!').to_string()
}

fn breadcrumb(ui: &mut Ui, tab: &mut Tab, w: f32, pi: usize, pal: &Pal, cmds: &mut Vec<Cmd>) {
    let (rect, bg) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
    ui.painter().rect_filled(rect, theme::RADIUS, pal.surface);
    if let Some(txt) = &mut tab.edit_path {
        // centred vertically in the pill (a plain `put` pins the text to the top edge)
        let te = egui::TextEdit::singleline(txt).id(egui::Id::new(("pathbar-edit", pi))).frame(egui::Frame::NONE).desired_width(w - 28.0).font(FontId::proportional(14.0)).margin(Margin::symmetric(0, 0));
        let mut cell = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(14.0, 0.0))).layout(Layout::left_to_right(Align::Center)));
        let r = cell.add(te);
        if tab.focus_path { r.request_focus(); tab.focus_path = false; } else if !r.has_focus() && !r.lost_focus() { tab.edit_path = None; return; }
        // Breadcrumb path completion popup
        let comps = crate::extras::path_completions(txt);
        if ui.input(|i| i.key_pressed(egui::Key::Tab)) {
            if let Some(first) = comps.first() {
                *txt = first.to_string_lossy().into_owned();
                r.request_focus();
            }
        }
        let mut picked_comp: Option<PathBuf> = None;
        if !comps.is_empty() && r.has_focus() {
            egui::Area::new(egui::Id::new(("path-comp", pi))).order(egui::Order::Foreground).fixed_pos(pos2(rect.left(), rect.bottom() + 4.0)).show(ui.ctx(), |ui| {
                float_card(pal).inner_margin(Margin::same(6)).show(ui, |ui| {
                    ui.set_width(w.min(420.0));
                    for c in &comps {
                        let lbl = c.to_string_lossy().into_owned();
                        if ui.selectable_label(false, RichText::new(&lbl).size(12.5)).clicked() { picked_comp = Some(c.clone()); }
                    }
                });
            });
        }
        if let Some(p) = picked_comp {
            tab.edit_path = None;
            cmds.push(Cmd::FocusPane(pi));
            cmds.push(Cmd::Go(p));
            return;
        }
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if r.lost_focus() && enter {
            let t = txt.trim().to_string();
            let p = if let Some(rest) = t.strip_prefix('~') { dirs::home_dir().unwrap_or_default().join(rest.trim_start_matches('/')) } else { PathBuf::from(&t) };
            tab.edit_path = None;
            cmds.push(Cmd::FocusPane(pi));
            if p.is_dir() { cmds.push(Cmd::Go(p)); } else if p.exists() { cmds.push(Cmd::Open(p)); }
        } else if r.lost_focus() { tab.edit_path = None; }
        return;
    }
    let full = display_path(&tab.path);
    let raw = tab.path.to_string_lossy().into_owned();
    if bg.clicked() { tab.edit_path = Some(raw.clone()); tab.focus_path = true; }
    bg.context_menu(|ui| {
        if ui.button("Copy path").clicked() { ui.ctx().copy_text(full.clone()); cmds.push(Cmd::Toast("Path copied".into())); ui.close(); }
        if ui.button("Edit path").clicked() { tab.edit_path = Some(raw.clone()); tab.focus_path = true; ui.close(); }
    });
    let items: Vec<(String, PathBuf)> = crumbs(&tab.path).into_iter().map(|(l, p)| (crate::rtl::display(&l).into_owned(), p)).collect();
    let font = FontId::proportional(13.5);
    let widths: Vec<f32> = items.iter().map(|(l, _)| if l == "Home" { 28.0 } else { ui.painter().layout_no_wrap(l.clone(), font.clone(), pal.text).size().x + 14.0 }).collect();
    let mut start = 0;
    let mut total: f32 = widths.iter().map(|x| x + 14.0).sum::<f32>() + 8.0;
    while total > w - 20.0 && start < items.len() - 1 { total -= widths[start] + 14.0; start += 1; }
    let mut x = rect.left() + 8.0;
    if start > 0 { ui.painter().text(pos2(x, rect.center().y), Align2::LEFT_CENTER, "…", font.clone(), pal.muted); x += 18.0; }
    let last = items.len() - 1;
    for (i, (label, target)) in items.iter().enumerate().skip(start) {
        let sw = widths[i];
        let sr = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(sw, 26.0));
        let resp = ui.interact(sr, egui::Id::new(("crumb", pi, i)), Sense::click());
        if resp.hovered() { ui.painter().rect_filled(sr, theme::RADIUS_SM, pal.hover); }
        if resp.dnd_hover_payload::<DragPaths>().is_some() { ui.painter().rect_filled(sr, theme::RADIUS_SM, pal.accent.gamma_multiply(0.30)); }
        if label == "Home" { icons::paint(ui.painter(), Rect::from_center_size(sr.center(), vec2(15.0, 15.0)), Ic::Home, pal.text); }
        else { ui.painter().text(sr.center(), Align2::CENTER_CENTER, label, font.clone(), if i == last { pal.text } else { pal.muted }); }
        if resp.clicked() { cmds.push(Cmd::FocusPane(pi)); cmds.push(Cmd::Go(target.clone())); }
        resp.context_menu(|ui| {
            if ui.button("Copy path").clicked() { ui.ctx().copy_text(display_path(target)); cmds.push(Cmd::Toast("Path copied".into())); ui.close(); }
        });
        if let Some(p) = resp.dnd_release_payload::<DragPaths>() { if !is_special(target) { cmds.push(Cmd::Drop(p.0.clone(), target.clone(), ui.input(|i| i.modifiers.ctrl))); } }
        x += sw;
        if i != last { icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 6.0, rect.center().y), vec2(12.0, 12.0)), Ic::ChevronRight, pal.faint); x += 14.0; }
    }
}

// ---------------------------------------------------------------- sidebar
fn side_row(ui: &mut Ui, ic: Ic, label: &str, active: bool, dot: Option<Color32>, pal: &Pal) -> egui::Response { side_row_t(ui, ic, label, active, dot, pal, None) }

fn side_row_t(ui: &mut Ui, ic: Ic, label: &str, active: bool, dot: Option<Color32>, pal: &Pal, tint: Option<Color32>) -> egui::Response { side_row_x(ui, ic, label, active, dot, pal, tint, None) }

fn side_row_x(ui: &mut Ui, ic: Ic, label: &str, active: bool, dot: Option<Color32>, pal: &Pal, tint: Option<Color32>, themed: Option<egui::TextureHandle>) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
    if active { ui.painter().rect_filled(rect, theme::RADIUS, pal.sel); ui.painter().rect_filled(Rect::from_center_size(pos2(rect.left() + 2.0, rect.center().y), vec2(3.0, 16.0)), 1.5, pal.accent); }
    else if resp.hovered() { ui.painter().rect_filled(rect, theme::RADIUS, pal.hover); }
    if let Some(c) = dot { ui.painter().circle_filled(pos2(rect.left() + 20.0, rect.center().y), 5.0, c); }
    else if let Some(tex) = themed { ui.painter().image(tex.id(), Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), vec2(20.0, 20.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
    else { icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), vec2(16.0, 16.0)), ic, tint.unwrap_or(if active { pal.text } else { pal.muted })); }
    ui.painter().with_clip_rect(rect).text(pos2(rect.left() + 38.0, rect.center().y), Align2::LEFT_CENTER, crate::rtl::display(label), FontId::proportional(13.5), if active { pal.text } else { pal.text.gamma_multiply(0.92) });
    if resp.dnd_hover_payload::<DragPaths>().is_some() { ui.painter().rect_filled(rect, theme::RADIUS, pal.accent.gamma_multiply(0.30)); }
    resp
}

fn section(ui: &mut Ui, title: &str, pal: &Pal) { ui.add_space(12.0); ui.horizontal(|ui| { ui.add_space(12.0); ui.label(RichText::new(title).semi().size(11.5).color(pal.faint)); }); ui.add_space(3.0); }

fn sidebar(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let cur = app.panes[app.focus].tab().path.clone();
    let tagf = app.panes[app.focus].tab().tag_filter;
    let ctrl = ui.input(|i| i.modifiers.ctrl);
    let App { cmds, cfg, drives, devices, remotes, icons: themed_icons, kde_devices, tree, notify, .. } = app;
    let cfg_ro: &crate::config::Config = &*cfg;
    let ppp = ui.ctx().pixels_per_point();
    let place = |ui: &mut Ui, cmds: &mut Vec<Cmd>, themed_icons: &mut crate::themeicons::ThemeIcons, ic: Ic, name: &str, p: PathBuf, pinned: bool| {
        let tex = if ic == Ic::Folder || ic == Ic::Image || ic == Ic::Music || ic == Ic::Video || ic == Ic::Download || ic == Ic::Star { themed_icons.folder(ui.ctx(), &p, cfg_ro.folder_colors.get(p.to_string_lossy().as_ref()).map(|s| s.as_str()), 20.0 * ppp) } else { None };
        let r = side_row_x(ui, ic, name, cur == p, None, &pal, icons::folder_color(cfg_ro, &p), tex);
        if r.clicked() { cmds.push(Cmd::Go(p.clone())); }
        if r.middle_clicked() { cmds.push(Cmd::OpenNewTab(p.clone())); }
        if let Some(d) = r.dnd_release_payload::<DragPaths>() { cmds.push(Cmd::Drop(d.0.clone(), p.clone(), ctrl)); }
        r.context_menu(|ui| {
            views::flat_menu(ui);
            if views::item(ui, "Open in new tab", "") { cmds.push(Cmd::OpenNewTab(p.clone())); }
            if views::item(ui, "Open terminal here", "") { cmds.push(Cmd::OpenTerminal(p.clone())); }
            if pinned && views::item(ui, "Unpin", "") { cmds.push(Cmd::Unpin(p.to_string_lossy().into_owned())); }
        });
    };
    let hidden_ui: Vec<String> = cfg.hidden_ui.clone();
    let show = |id: &str| !hidden_ui.iter().any(|h| h == id);
    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
        if side_row(ui, Ic::Gear, "Settings", false, None, &pal).clicked() { cmds.push(Cmd::Settings); }
        if side_row(ui, Ic::Trash, "Free Up Space", false, Some(pal.accent), &pal).clicked() { cmds.push(Cmd::FreeUpSpace); }
        ui.add_space(4.0);
        ui.with_layout(Layout::top_down(Align::Min), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = match cfg.sidebar_density.as_str() { "compact" => 0.0, "comfortable" => 4.0, _ => 1.0 };
                let home_tex = themed_icons.named(ui.ctx(), "user-home", 20.0 * ppp);
                let r = side_row_x(ui, Ic::Home, "Home", Some(cur.clone()) == dirs::home_dir(), None, &pal, None, home_tex);
                if r.clicked() { if let Some(h) = dirs::home_dir() { cmds.push(Cmd::Go(h)); } }
                if let (Some(d), Some(h)) = (r.dnd_release_payload::<DragPaths>(), dirs::home_dir()) { cmds.push(Cmd::Drop(d.0.clone(), h, ctrl)); }
                if show("side-recent") {
                place(ui, cmds, &mut *themed_icons, Ic::Clock, "Recent files", PathBuf::from(crate::recent::FILES), false);
                place(ui, cmds, &mut *themed_icons, Ic::Clock, "Recent folders", PathBuf::from(crate::recent::FOLDERS), false);
                }
                if show("side-pinned") {
                let user_dirs = [("Desktop", dirs::desktop_dir()), ("Downloads", dirs::download_dir()), ("Documents", dirs::document_dir()), ("Pictures", dirs::picture_dir()), ("Music", dirs::audio_dir()), ("Videos", dirs::video_dir())];
                if !cfg.pinned.is_empty() || user_dirs.iter().any(|(_, p)| p.as_ref().is_some_and(|p| p.exists())) { section(ui, "Favorites", &pal); }
                // the usual folders as a grid of coloured icons
                let favs: Vec<(&str, PathBuf, Ic, Color32)> = user_dirs.into_iter().filter_map(|(name, p)| p.filter(|p| p.exists()).map(|p| match name {
                    "Desktop" => (name, p, Ic::Desktop, Color32::from_rgb(41, 182, 198)),
                    "Downloads" => (name, p, Ic::Download, Color32::from_rgb(61, 187, 122)),
                    "Documents" => (name, p, Ic::Doc, Color32::from_rgb(86, 143, 245)),
                    "Pictures" => (name, p, Ic::Image, Color32::from_rgb(208, 107, 216)),
                    "Music" => (name, p, Ic::Music, Color32::from_rgb(66, 194, 140)),
                    _ => (name, p, Ic::Video, Color32::from_rgb(239, 106, 120)),
                })).collect();
                let cw = ((ui.available_width() - 4.0) / 3.0).floor().max(54.0);
                for chunk in favs.chunks(3) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        for (label, p, ic, col) in chunk {
                            let (rect, r) = ui.allocate_exact_size(vec2(cw, 54.0), Sense::click());
                            let active = cur == *p;
                            if active { ui.painter().rect_filled(rect.shrink(2.0), 10.0, pal.sel); } else if r.hovered() { ui.painter().rect_filled(rect.shrink(2.0), 10.0, pal.hover); }
                            icons::paint(ui.painter(), Rect::from_center_size(pos2(rect.center().x, rect.top() + 19.0), vec2(22.0, 22.0)), *ic, *col);
                            ui.painter().text(pos2(rect.center().x, rect.top() + 41.0), Align2::CENTER_CENTER, label, FontId::proportional(if label.len() > 8 { 10.5 } else { 11.5 }), if active { pal.text } else { pal.muted });
                            if r.clicked() { cmds.push(Cmd::Go(p.clone())); }
                            if r.middle_clicked() { cmds.push(Cmd::OpenNewTab(p.clone())); }
                            if let Some(d) = r.dnd_release_payload::<DragPaths>() { cmds.push(Cmd::Drop(d.0.clone(), p.clone(), ctrl)); }
                            let pp = p.clone();
                            r.context_menu(|ui| {
                                views::flat_menu(ui);
                                if views::item(ui, "Open in new tab", "") { cmds.push(Cmd::OpenNewTab(pp.clone())); }
                                if views::item(ui, "Open terminal here", "") { cmds.push(Cmd::OpenTerminal(pp.clone())); }
                            });
                        }
                    });
                }
                for s in cfg.pinned.clone() { let p = PathBuf::from(&s); let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(s.clone()); place(ui, cmds, &mut *themed_icons, Ic::Star, &n, p, true); }
                }
                if show("side-tree") {
                if let Some(home) = dirs::home_dir() {
                    section(ui, "Folders", &pal);
                    tree.show(ui, &home, &mut crate::tree::View { current: &cur, cfg, icons: &mut *themed_icons, cmds: &mut *cmds, pal: &pal, notify });
                }
                }
                if show("side-drives") {
                section(ui, "Drives", &pal);
                place(ui, cmds, &mut *themed_icons, Ic::Drive, "This PC", PathBuf::from(COMPUTER), false);
                // the system disk is one of the drives below, under its own label: no second row for the same place
                if cfg!(unix) && !drives.iter().any(|d| d.mount.as_deref() == Some(Path::new("/"))) { place(ui, cmds, &mut *themed_icons, Ic::Drive, "File system", PathBuf::from("/"), false); }
                for d in drives.iter() {
                    let active = d.mount.as_ref().is_some_and(|m| if m == Path::new("/") { cur == *m } else { cur.starts_with(m) });
                    let r = side_row(ui, Ic::Drive, &d.label, active, None, &pal);
                    if let Some(m) = &d.mount {
                        let br = Rect::from_min_size(pos2(r.rect.left() + 38.0, r.rect.bottom() - 5.0), vec2(r.rect.width() - 50.0, 2.5));
                        ui.painter().rect_filled(br, 1.5, pal.surface);
                        let used = if d.size > 0 { (d.used as f32 / d.size as f32).clamp(0.0, 1.0) } else { 0.0 };
                        ui.painter().rect_filled(Rect::from_min_size(br.min, vec2(br.width() * used, br.height())), 1.5, if used > 0.9 { Color32::from_rgb(230, 80, 70) } else { pal.accent });
                        if r.clicked() { cmds.push(Cmd::Go(m.clone())); }
                        if let Some(dp) = r.dnd_release_payload::<DragPaths>() { cmds.push(Cmd::Drop(dp.0.clone(), m.clone(), ctrl)); }
                    } else if r.clicked() { cmds.push(Cmd::Mount(d.dev.clone())); }
                    let (dev, mount, removable) = (d.dev.clone(), d.mount.clone(), d.removable);
                    r.context_menu(|ui| {
                        views::flat_menu(ui);
                        if let Some(m) = &mount { if views::item(ui, "Open in new tab", "") { cmds.push(Cmd::OpenNewTab(m.clone())); } if cfg!(unix) && !dev.is_empty() && m != Path::new("/") && views::item(ui, "Unmount", "") { cmds.push(Cmd::Unmount(dev.clone())); } } else if views::item(ui, "Mount", "") { cmds.push(Cmd::Mount(dev.clone())); }
                        if removable && views::item(ui, "Eject", "") { cmds.push(Cmd::Eject(dev.clone())); }
                    });
                }
                }
                if show("side-network") {
                section(ui, "Network", &pal);
                for (label, p) in crate::drives::network_mounts() {
                    let r = side_row(ui, Ic::Network, &label, cur.starts_with(&p), None, &pal);
                    if r.clicked() { cmds.push(Cmd::Go(p.clone())); }
                    r.context_menu(|ui| { views::flat_menu(ui); if views::item(ui, "Disconnect", "") { cmds.push(Cmd::Disconnect(p.clone())); } });
                }
                if side_row(ui, Ic::Plus, "Connect to server…", false, None, &pal).clicked() { cmds.push(Cmd::Connect); }
                }
                if !devices.is_empty() || !kde_devices.is_empty() {
                    section(ui, "Devices", &pal);
                    for d in devices.iter() { if side_row(ui, Ic::Drive, &d.name, false, None, &pal).clicked() { cmds.push(Cmd::MountDevice(d.args.clone())); } }
                    for kd in kde_devices.iter() {
                        let r = side_row(ui, Ic::Network, &kd.name, false, Some(Color32::from_rgb(80, 200, 140)), &pal);
                        if r.clicked() {
                            if let Some(m) = &kd.mount { cmds.push(Cmd::Go(m.clone())); }
                            else { cmds.push(Cmd::Toast(format!("{} connected via KDE Connect — right-click any file to send", kd.name))); }
                        }
                    }
                }
                if show("side-bookmarks") {
                    section(ui, "Web bookmarks", &pal);
                    let mut last_col = String::new();
                    for (bi, bm) in cfg.web_bookmarks.iter().enumerate() {
                        if !bm.collection.is_empty() && bm.collection != last_col {
                            last_col = bm.collection.clone();
                            ui.horizontal(|ui| { ui.add_space(14.0); ui.label(RichText::new(&bm.collection).size(10.5).color(pal.faint)); });
                        }
                        let r = side_row(ui, Ic::Network, &bm.title, false, None, &pal);
                        if r.clicked() { let _ = crate::apps::open_default(Path::new(&bm.url)); }
                        r.context_menu(|ui| {
                            views::flat_menu(ui);
                            if views::item(ui, "Copy URL", "") { ui.ctx().copy_text(bm.url.clone()); cmds.push(Cmd::Toast("URL copied".into())); }
                            if views::item(ui, "Remove bookmark", "") { cmds.push(Cmd::RemoveWebBookmark(bi)); }
                        });
                    }
                    if side_row(ui, Ic::Plus, "Add bookmark…", false, None, &pal).clicked() { cmds.push(Cmd::AddWebBookmark); }
                }
                if show("side-cloud") {
                if let Some(rs) = remotes {
                    section(ui, "Cloud", &pal);
                    for rname in rs.iter() {
                        let dir = crate::drives::cloud_dir(rname);
                        let mounted = crate::drives::is_mounted(&dir);
                        let r = side_row(ui, Ic::Cloud, rname.trim_end_matches(':'), mounted && cur.starts_with(&dir), None, &pal);
                        if r.clicked() { if mounted { cmds.push(Cmd::Go(dir.clone())); } else { cmds.push(Cmd::CloudMount(rname.clone())); } }
                        r.context_menu(|ui| { views::flat_menu(ui); if mounted { if views::item(ui, "Open in new tab", "") { cmds.push(Cmd::OpenNewTab(dir.clone())); } if views::item(ui, "Disconnect", "") { cmds.push(Cmd::CloudUnmount(dir.clone())); } } else if views::item(ui, "Connect", "") { cmds.push(Cmd::CloudMount(rname.clone())); } });
                    }
                    if side_row(ui, Ic::Plus, "Add cloud drive…", false, None, &pal).clicked() { cmds.push(Cmd::CloudSetup); }
                }
                }
                if show("side-tags") {
                let tags_id = egui::Id::new("sidebar-tags-open");
                let mut tags_open = ui.data_mut(|d| d.get_persisted::<bool>(tags_id)).unwrap_or(false) || tagf.is_some();
                ui.add_space(12.0);
                let hr = ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    let (cr, _) = ui.allocate_exact_size(vec2(9.0, 12.0), Sense::hover());
                    let c = cr.center();
                    let pts = if tags_open { vec![c + vec2(-3.5, -1.5), c + vec2(3.5, -1.5), c + vec2(0.0, 2.5)] } else { vec![c + vec2(-1.5, -3.5), c + vec2(-1.5, 3.5), c + vec2(2.5, 0.0)] };
                    ui.painter().add(egui::Shape::convex_polygon(pts, pal.faint, egui::Stroke::NONE));
                    ui.label(RichText::new("Tags").semi().size(11.5).color(pal.faint));
                }).response.interact(Sense::click());
                if hr.clicked() { tags_open = !tags_open; ui.data_mut(|d| d.insert_persisted(tags_id, tags_open)); }
                ui.add_space(3.0);
                if tags_open { for (i, n) in icons::TAG_NAMES.iter().enumerate() { if side_row(ui, Ic::Tag, n, tagf == Some(i as u8), Some(icons::tag_color(i as u8)), &pal).clicked() { cmds.push(Cmd::FilterTag(i as u8)); } } }
                }
                if show("side-trash") {
                ui.add_space(10.0);
                let r = side_row(ui, Ic::Trash, "Trash", is_trash(&cur), None, &pal);
                if r.clicked() { cmds.push(Cmd::GoTrash); }
                if let Some(d) = r.dnd_release_payload::<DragPaths>() { cmds.push(Cmd::Trash(d.0.clone())); }
                r.context_menu(|ui| { views::flat_menu(ui); if views::item(ui, "Empty Trash", "") { cmds.push(Cmd::EmptyTrash); } });
                }
            });
        });
    });
}

// ---------------------------------------------------------------- preview pane
fn preview_pane(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let t = app.panes[app.focus].tab();
    let n_sel = t.selected.len();
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        if n_sel == 0 {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| { ui.label(RichText::new(crate::rtl::display(&t.title()).into_owned()).semi().size(17.0)); ui.label(RichText::new(format!("{} items", t.view.len())).color(pal.muted)); if let Some((free, total)) = t.free { ui.add_space(6.0); ui.label(RichText::new(format!("{} free of {}", fsx::human_size(free), fsx::human_size(total))).color(pal.faint)); } });
            return;
        }
        if n_sel > 1 {
            let size: u64 = t.selected_entries().iter().filter(|e| !e.is_dir).map(|e| e.size).sum();
            ui.add_space(30.0);
            ui.vertical_centered(|ui| { ui.label(RichText::new(format!("{n_sel} items selected")).semi().size(17.0)); ui.label(RichText::new(fsx::human_size(size)).color(pal.muted)); });
            return;
        }
        let Some(e) = t.selected_entries().first().map(|e| (*e).clone()) else { return };
        let w = ui.available_width();
        if !app.preview.pages.is_empty() {
            let n = app.preview.pages.len();
            for (i, tex) in app.preview.pages.iter().enumerate() {
                let ts = tex.size_vec2();
                let h = w * ts.y / ts.x;
                let (pr, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
                ui.painter().rect_filled(pr, 4, Color32::WHITE);
                ui.painter().image(tex.id(), pr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                if n > 1 || app.preview.total_pages.unwrap_or(0) > 1 { ui.add(egui::Label::new(RichText::new(format!("Page {} of {}", i + 1, app.preview.total_pages.unwrap_or(n as u32))).size(11.0).color(pal.faint))); }
                ui.add_space(8.0);
            }
            if let Some(t) = app.preview.total_pages { if t as usize > n { ui.label(RichText::new(format!("+ {} more pages", t as usize - n)).size(11.5).color(pal.muted)); } }
        } else if let Some(doc) = app.preview.doc.clone() {
            crate::docview::show(ui, &doc, w, &pal);
        } else {
        let (r, _) = ui.allocate_exact_size(vec2(w, (w * 0.7).min(230.0)), Sense::hover());
        ui.painter().rect_filled(r, 10, pal.surface);
        match app.thumbs.get(&e) {
            Some(tex) => { let ts = tex.resolution_vec2(); let s = ((r.width() - 12.0) / ts.x).min((r.height() - 12.0) / ts.y).min(2.0); ui.painter().image(tex.id(), Rect::from_center_size(r.center(), ts * s), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }
            None => { icons::paint_entry_c(ui.painter(), Rect::from_center_size(r.center(), vec2(72.0, 72.0)), &e, &pal, icons::folder_color(&app.cfg, &e.path)); }
        }
        }
        ui.add_space(12.0);
        ui.add(egui::Label::new(RichText::new(crate::rtl::display(&e.name).into_owned()).semi().size(16.0)).wrap());
        ui.add_space(6.0);
        egui::Grid::new("pv").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            let row = |ui: &mut Ui, k: &str, v: String| { ui.label(RichText::new(k).color(pal.faint).size(12.0)); ui.add(egui::Label::new(RichText::new(v).size(13.0)).wrap()); ui.end_row(); };
            row(ui, "Type", fsx::kind_name(&e));
            if !e.is_dir { row(ui, "Size", format!("{} ({} bytes)", fsx::human_size(e.size), e.size)); }
            else if let Some(s) = t.dir_sizes.get(&e.path) { row(ui, "Size", fsx::human_size(*s)); }
            if let Some((w, h)) = app.preview.dims { row(ui, "Dimensions", format!("{w} × {h}")); }
            row(ui, "Modified", fsx::format_rel(e.mtime));
            row(ui, "Permissions", format!("{:04o}", e.mode & 0o7777));
            row(ui, "Location", e.path.parent().map(|p| p.display().to_string()).unwrap_or_default());
        });
        if let Some(txt) = &app.preview.text {
            ui.add_space(10.0);
            Frame::new().fill(pal.surface).corner_radius(theme::RADIUS).inner_margin(Margin::same(10)).show(ui, |ui| { ui.set_min_width(ui.available_width()); ui.add(egui::Label::new(RichText::new(txt.as_str()).monospace().size(11.0).color(pal.muted)).wrap()); });
        }
    });
}

// ---------------------------------------------------------------- status
fn status_bar(app: &mut App, ui: &mut Ui) {
    let pal = app.pal;
    let fi = app.focus;
    let t = app.panes[fi].tab();
    let key = (t.selected.len() as u64) << 40 ^ (t.view.len() as u64) << 12 ^ t.cursor.unwrap_or(0) as u64;
    let text = match app.status_cache.get(&fi) {
        Some((k, s)) if *k == key => s.clone(),
        _ => {
            let mut s = format!("{} item{}", t.view.len(), if t.view.len() == 1 { "" } else { "s" });
            if t.entries.len() != t.view.len() && t.filter.is_empty() { s.push_str(&format!(" ({} hidden)", t.entries.len().saturating_sub(t.view.len()))); }
            if !t.selected.is_empty() {
                let size: u64 = if t.selected.len() < 5000 { t.selected_entries().iter().filter(|e| !e.is_dir).map(|e| e.size).sum() } else { 0 };
                s.push_str(&format!("   ·   {} selected{}", t.selected.len(), if size > 0 { format!(" · {}", fsx::human_size(size)) } else { String::new() }));
            }
            app.status_cache.insert(fi, (key, s.clone()));
            s
        }
    };
    let app_grid = matches!(app.panes[fi].tab().mode, ViewMode::Grid | ViewMode::Photos);
    let icon_size = app.cfg.icon_size;
    let mut new_icon: Option<f32> = None;
    let t = app.panes[fi].tab();
    ui.horizontal_centered(|ui| {
        ui.label(RichText::new(text).size(12.0).color(pal.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if app.demo.is_none() && ui.max_rect().width() > 900.0 { ui.label(RichText::new(crate::distro::get().line()).size(12.0).color(pal.muted)).on_hover_text("The Linux you are running on"); ui.add_space(12.0); }
            if t.loading { ui.label(RichText::new("loading…").size(12.0).color(pal.muted)); }
            else if app_grid && t.search.is_none() {
                let mut sz = icon_size;
                ui.spacing_mut().slider_width = 110.0;
                if ui.add(egui::Slider::new(&mut sz, 48.0..=192.0).show_value(false)).on_hover_text("Icon size (Ctrl+scroll)").changed() { new_icon = Some(sz); }
            }
            if let Some(b) = &t.git { ui.add_space(10.0); ui.label(RichText::new(format!("git: {b}")).size(12.0).color(pal.accent)); }
            if let Some((free, total)) = t.free { ui.add_space(12.0); ui.label(RichText::new(format!("{} free of {}", fsx::human_size(free), fsx::human_size(total))).size(12.0).color(pal.faint)); }
        });
    });
    if let Some(v) = new_icon { app.cfg.icon_size = v; app.cfg_dirty = true; }
}

// ---------------------------------------------------------------- overlays
fn float_card(pal: &Pal) -> Frame {
    Frame::new().fill(pal.card).corner_radius(12).inner_margin(Margin::same(12)).shadow(egui::Shadow { offset: [0, 8], blur: 26, spread: 0, color: Color32::from_black_alpha(if pal.light { 50 } else { 120 }) })
}

pub fn overlays(app: &mut App, ctx: &Context) {
    let pal = app.pal;
    if let Some(p) = egui::DragAndDrop::payload::<DragPaths>(ctx) {
        crate::extras::draw_drag_stack(ctx, &p.0, &pal);
    }
    app.cascade.update_and_draw(ctx, &pal, &mut app.cmds);
    app.folder_peek.draw(ctx, &pal, &app.notify);
    app.throw_anim.draw(ctx, &pal);
    if !app.jobs.is_empty() {
        egui::Area::new(egui::Id::new("jobs")).order(egui::Order::Foreground).anchor(Align2::RIGHT_BOTTOM, [-20.0, -42.0]).show(ctx, |ui| {
            float_card(&pal).show(ui, |ui| {
                ui.set_width(300.0);
                for (j, _) in &app.jobs {
                    use std::sync::atomic::Ordering::Relaxed;
                    let fin = j.finished.load(Relaxed);
                    ui.horizontal(|ui| {
                        ui.add(egui::Label::new(RichText::new(&j.title).size(12.5).semi()).truncate());
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !fin {
                                if icon_btn(ui, Ic::Close, "Cancel", true, false, &pal) { j.cancel.store(true, Relaxed); }
                                let paused = j.pause.load(Relaxed);
                                if icon_btn(ui, if paused { Ic::Play } else { Ic::Pause }, if paused { "Resume" } else { "Pause" }, true, false, &pal) { j.pause.store(!paused, Relaxed); }
                            } else { let (r, _) = ui.allocate_exact_size(vec2(16.0, 16.0), Sense::hover()); icons::paint(ui.painter(), r, Ic::Check, Color32::from_rgb(90, 200, 120)); }
                        });
                    });
                    let cur = j.current.lock().map(|c| c.clone()).unwrap_or_default();
                    ui.add(egui::ProgressBar::new(j.fraction()).fill(pal.accent).desired_height(6.0).corner_radius(3));
                    let sp = if j.total.load(Relaxed) > 1000 && !fin { format!("   {}/s", fsx::human_size(j.speed() as u64)) } else { String::new() };
                    ui.label(RichText::new(format!("{cur}{sp}")).size(11.0).color(pal.muted));
                    ui.add_space(4.0);
                }
            });
        });
    }
    if !app.toasts.is_empty() {
        egui::Area::new(egui::Id::new("toasts")).order(egui::Order::Tooltip).anchor(Align2::CENTER_BOTTOM, [0.0, -46.0]).interactable(false).show(ctx, |ui| {
            for t in app.toasts.iter().rev().take(3) {
                float_card(&pal).fill(if t.err { Color32::from_rgb(150, 50, 45) } else { pal.card }).inner_margin(Margin::symmetric(16, 9)).show(ui, |ui| { ui.label(RichText::new(&t.text).color(if t.err { Color32::WHITE } else { pal.text })); });
                ui.add_space(4.0);
            }
        });
    }
    if app.debug_menu > 0 {
        let App { cfg, panes, thumbs, cmds, apps, notify, cut_set, focus, debug_menu, pal, icons, cascade, folder_peek, kde_devices, .. } = app;
        let tab = panes[*focus].tab();
        let pal = *pal;
        let mut sink: Vec<Cmd> = vec![];
        let mut no_rename: Option<RenameSt> = None;
        let _ = cmds;
        let mut vc = ViewCtx { pal: &pal, cfg, cmds: &mut sink, thumbs, cut: cut_set, can_paste: true, pane: 0, focused: true, apps, notify, pinned: &[], rename: &mut no_rename, icons, cascade, folder_peek, kde_devices };
        egui::Window::new("menu-preview").title_bar(false).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            if *debug_menu == 1 { if let Some(e) = tab.selected_entries().first().map(|e| (*e).clone()) { views::entry_menu(ui, &e, vec![e.path.clone()], &mut vc, false); } }
            else { views::background_menu(ui, tab, &mut vc); }
        });
    }
    if app.ql.is_some() { quick_look(app, ctx); }
}

fn quick_look(app: &mut App, ctx: &Context) {
    let pal = app.pal;
    let screen = ctx.content_rect();
    let mut close = false;
    egui::Area::new(egui::Id::new("qlbd")).order(egui::Order::Foreground).fixed_pos(pos2(0.0, 0.0)).show(ctx, |ui| {
        let r = ui.allocate_rect(screen, Sense::click());
        ui.painter().rect_filled(screen, theme::WINDOW_R, Color32::from_black_alpha(150));
        if r.clicked() { close = true; }
    });
    let Some(q) = &app.ql else { return };
    let size = vec2((screen.width() * 0.8).min(1100.0), (screen.height() * 0.82).min(800.0));
    let mut frame = float_card(&pal).inner_margin(Margin::same(16));
    if pal.glass { frame = frame.fill(Color32::TRANSPARENT); }
    egui::Window::new("ql").title_bar(false).collapsible(false).resizable(false).fixed_size(size).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).order(egui::Order::Tooltip).frame(frame).show(ctx, |ui| {
        // the pane is sized from what is drawn on it, so its place under that is reserved first
        let under = ui.painter().add(egui::Shape::Noop);
        ui.horizontal(|ui| {
            let name = q.path.file_name().map(|n| crate::rtl::display(&n.to_string_lossy()).into_owned()).unwrap_or_default();
            ui.label(RichText::new(name).size(16.0).semi());
            if let Some(e) = &q.entry { ui.label(RichText::new(format!("{}  ·  {}", fsx::kind_name(e), fsx::human_size(e.size))).color(pal.muted)); }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Close").clicked() { close = true; }
                if ui.button("Open").clicked() { let _ = crate::apps::open_default(&q.path); }
            });
        });
        ui.add_space(6.0);
        let avail = ui.available_size();
        if let Some(tex) = &q.tex {
            let ts = tex.resolution_vec2();
            let s = (avail.x / ts.x).min(avail.y / ts.y).min(4.0);
            let (r, _) = ui.allocate_exact_size(avail, Sense::hover());
            ui.painter().image(tex.id(), Rect::from_center_size(r.center(), ts * s), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        } else if let Some(doc) = &q.doc {
            let doc = doc.clone();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let w = (avail.x - 24.0).clamp(280.0, 720.0);
                ui.vertical_centered(|ui| crate::docview::show(ui, &doc, w, &pal));
            });
        } else if let Some(t) = &q.text {
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| { ui.add(egui::Label::new(RichText::new(t.as_str()).monospace().size(12.5)).extend()); });
        } else if q.rx.is_some() {
            ui.centered_and_justified(|ui| { ui.spinner(); });
        } else if let Some(e) = &q.entry {
            if let Some(tex) = app.thumbs.get(e) {
                let ts = tex.resolution_vec2(); let s = (avail.x / ts.x).min(avail.y / ts.y).min(3.0);
                let (r, _) = ui.allocate_exact_size(avail, Sense::hover());
                ui.painter().image(tex.id(), Rect::from_center_size(r.center(), ts * s), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            } else {
                let (r, _) = ui.allocate_exact_size(avail, Sense::hover());
                icons::paint_entry(ui.painter(), Rect::from_center_size(r.center(), vec2(120.0, 120.0)), e, &pal);
                ui.painter().text(r.center() + vec2(0.0, 90.0), Align2::CENTER_CENTER, "No preview available", FontId::proportional(14.0), pal.muted);
            }
        }
        if pal.glass {
            let r = ui.min_rect().expand(16.0);
            ui.painter().with_clip_rect(r).set(under, crate::glass::shape(r, 12.0, &pal, pal.card.gamma_multiply(0.78)));
        }
    });
    if close { app.ql = None; }
}
