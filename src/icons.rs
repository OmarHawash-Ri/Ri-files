// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Crisp vector icons drawn with the painter (no font or image dependencies).
use crate::fsx::{Entry, Media};
use eframe::egui::{self, pos2, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Ic {
    Back, Forward, Up, Refresh, Plus, Close, Search, Desktop, Grid, List, Columns, Details, Sidebar, Preview, Trash, Copy, Cut, Paste, Rename,
    Home, Folder, Drive, Star, Gear, Tag, Network, Check, ChevronRight, ChevronDown, ChevronUp, Undo, Redo, Split, Eye, Download, Cloud, Pause, Play, Archive, Image, Video, Music, Code, Doc, Link, Clock,
}

fn s(w: f32, c: Color32) -> Stroke { Stroke::new(w, c) }

pub fn paint(p: &Painter, r: Rect, ic: Ic, c: Color32) {
    let q = |x: f32, y: f32| -> Pos2 { pos2(r.left() + x * r.width(), r.top() + y * r.height()) };
    let w = (r.width() / 11.0).max(1.2);
    let line = |a: Pos2, b: Pos2| p.line_segment([a, b], s(w, c));
    let poly = |pts: &[Pos2]| { p.add(Shape::line(pts.to_vec(), s(w, c))); };
    match ic {
        Ic::Back => { poly(&[q(0.62, 0.2), q(0.32, 0.5), q(0.62, 0.8)]); }
        Ic::Forward => { poly(&[q(0.38, 0.2), q(0.68, 0.5), q(0.38, 0.8)]); }
        Ic::ChevronRight => { poly(&[q(0.4, 0.25), q(0.65, 0.5), q(0.4, 0.75)]); }
        Ic::Cloud => { p.circle_stroke(q(0.33, 0.62), r.width() * 0.16, s(w, c)); p.circle_stroke(q(0.52, 0.45), r.width() * 0.22, s(w, c)); p.circle_stroke(q(0.72, 0.62), r.width() * 0.15, s(w, c)); }
        Ic::ChevronUp => { poly(&[q(0.25, 0.6), q(0.5, 0.35), q(0.75, 0.6)]); }
        Ic::Undo | Ic::Redo => {
            let m = |x: f32| if ic == Ic::Redo { 1.0 - x } else { x };
            poly(&[q(m(0.38), 0.18), q(m(0.2), 0.38), q(m(0.38), 0.58)]);
            poly(&[q(m(0.2), 0.38), q(m(0.55), 0.38), q(m(0.72), 0.45), q(m(0.8), 0.6), q(m(0.72), 0.75), q(m(0.55), 0.82), q(m(0.4), 0.82)]);
        }
        Ic::ChevronDown => { poly(&[q(0.25, 0.4), q(0.5, 0.65), q(0.75, 0.4)]); }
        Ic::Up => { line(q(0.5, 0.82), q(0.5, 0.2)); poly(&[q(0.25, 0.43), q(0.5, 0.18), q(0.75, 0.43)]); }
        Ic::Refresh => {
            let ctr = q(0.5, 0.5); let rad = r.width() * 0.32;
            let pts: Vec<Pos2> = (0..=22).map(|i| { let a = -0.6 + i as f32 * 0.25; pos2(ctr.x + rad * a.cos(), ctr.y + rad * a.sin()) }).collect();
            p.add(Shape::line(pts, s(w, c)));
            poly(&[q(0.8, 0.12), q(0.82, 0.38), q(0.58, 0.34)]);
        }
        Ic::Plus => { line(q(0.5, 0.2), q(0.5, 0.8)); line(q(0.2, 0.5), q(0.8, 0.5)); }
        Ic::Close => { line(q(0.25, 0.25), q(0.75, 0.75)); line(q(0.75, 0.25), q(0.25, 0.75)); }
        Ic::Check => { poly(&[q(0.2, 0.55), q(0.42, 0.75), q(0.8, 0.28)]); }
        Ic::Search => { p.circle_stroke(q(0.43, 0.43), r.width() * 0.26, s(w, c)); line(q(0.63, 0.63), q(0.85, 0.85)); }
        Ic::Grid => { for (x, y) in [(0.15, 0.15), (0.55, 0.15), (0.15, 0.55), (0.55, 0.55)] { p.rect_stroke(Rect::from_min_max(q(x, y), q(x + 0.3, y + 0.3)), 2.0, s(w, c), StrokeKind::Inside); } }
        Ic::List | Ic::Details => { for y in [0.25, 0.5, 0.75] { line(q(0.2, y), q(0.8, y)); } }
        Ic::Columns => { for x in [0.15, 0.4, 0.65] { p.rect_stroke(Rect::from_min_max(q(x, 0.18), q(x + 0.2, 0.82)), 1.5, s(w, c), StrokeKind::Inside); } }
        Ic::Sidebar => { p.rect_stroke(Rect::from_min_max(q(0.15, 0.2), q(0.85, 0.8)), 2.5, s(w, c), StrokeKind::Inside); line(q(0.4, 0.2), q(0.4, 0.8)); }
        Ic::Preview => { p.rect_stroke(Rect::from_min_max(q(0.15, 0.2), q(0.85, 0.8)), 2.5, s(w, c), StrokeKind::Inside); line(q(0.6, 0.2), q(0.6, 0.8)); }
        Ic::Split => { p.rect_stroke(Rect::from_min_max(q(0.15, 0.2), q(0.85, 0.8)), 2.5, s(w, c), StrokeKind::Inside); line(q(0.5, 0.2), q(0.5, 0.8)); }
        Ic::Trash => { line(q(0.2, 0.28), q(0.8, 0.28)); line(q(0.4, 0.28), q(0.4, 0.16)); line(q(0.4, 0.16), q(0.6, 0.16)); line(q(0.6, 0.16), q(0.6, 0.28)); poly(&[q(0.28, 0.28), q(0.33, 0.84), q(0.67, 0.84), q(0.72, 0.28)]); }
        Ic::Copy => { p.rect_stroke(Rect::from_min_max(q(0.32, 0.32), q(0.82, 0.84)), 2.0, s(w, c), StrokeKind::Inside); poly(&[q(0.2, 0.62), q(0.2, 0.16), q(0.62, 0.16)]); }
        Ic::Cut => { p.circle_stroke(q(0.3, 0.76), r.width() * 0.1, s(w, c)); p.circle_stroke(q(0.7, 0.76), r.width() * 0.1, s(w, c)); line(q(0.34, 0.68), q(0.66, 0.18)); line(q(0.66, 0.68), q(0.34, 0.18)); }
        Ic::Paste => { p.rect_stroke(Rect::from_min_max(q(0.2, 0.22), q(0.8, 0.86)), 2.5, s(w, c), StrokeKind::Inside); p.rect_stroke(Rect::from_min_max(q(0.38, 0.12), q(0.62, 0.3)), 1.5, s(w, c), StrokeKind::Inside); }
        Ic::Rename => { line(q(0.2, 0.8), q(0.8, 0.8)); poly(&[q(0.3, 0.68), q(0.66, 0.18), q(0.8, 0.3), q(0.42, 0.7), q(0.28, 0.72), q(0.3, 0.68)]); }
        Ic::Home => { poly(&[q(0.15, 0.5), q(0.5, 0.18), q(0.85, 0.5)]); poly(&[q(0.25, 0.45), q(0.25, 0.82), q(0.75, 0.82), q(0.75, 0.45)]); }
        Ic::Folder => { poly(&[q(0.12, 0.3), q(0.12, 0.8), q(0.88, 0.8), q(0.88, 0.34), q(0.48, 0.34), q(0.4, 0.22), q(0.12, 0.22), q(0.12, 0.3)]); }
        Ic::Drive => { p.rect_stroke(Rect::from_min_max(q(0.12, 0.38), q(0.88, 0.7)), 3.0, s(w, c), StrokeKind::Inside); p.circle_filled(q(0.74, 0.54), r.width() * 0.04, c); line(q(0.2, 0.54), q(0.44, 0.54)); }
        Ic::Star => { let pts: Vec<Pos2> = (0..=10).map(|i| { let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0; let rad = if i % 2 == 0 { 0.4 } else { 0.17 }; q(0.5 + rad * a.cos(), 0.52 + rad * a.sin()) }).collect(); poly(&pts); }
        Ic::Gear => { p.circle_stroke(q(0.5, 0.5), r.width() * 0.17, s(w, c)); for i in 0..8 { let a = i as f32 * std::f32::consts::FRAC_PI_4; line(q(0.5 + 0.27 * a.cos(), 0.5 + 0.27 * a.sin()), q(0.5 + 0.38 * a.cos(), 0.5 + 0.38 * a.sin())); } }
        Ic::Tag => { poly(&[q(0.15, 0.2), q(0.5, 0.2), q(0.85, 0.55), q(0.55, 0.85), q(0.15, 0.45), q(0.15, 0.2)]); p.circle_filled(q(0.32, 0.37), r.width() * 0.05, c); }
        Ic::Network => { p.circle_stroke(q(0.5, 0.5), r.width() * 0.36, s(w, c)); line(q(0.14, 0.5), q(0.86, 0.5)); p.add(Shape::ellipse_stroke(q(0.5, 0.5), egui::vec2(r.width() * 0.15, r.width() * 0.36), s(w, c))); }
        Ic::Eye => { p.add(Shape::ellipse_stroke(q(0.5, 0.5), egui::vec2(r.width() * 0.38, r.width() * 0.22), s(w, c))); p.circle_filled(q(0.5, 0.5), r.width() * 0.09, c); }
        Ic::Download => { line(q(0.5, 0.15), q(0.5, 0.65)); poly(&[q(0.3, 0.46), q(0.5, 0.66), q(0.7, 0.46)]); line(q(0.2, 0.84), q(0.8, 0.84)); }
        Ic::Pause => { line(q(0.35, 0.22), q(0.35, 0.78)); line(q(0.65, 0.22), q(0.65, 0.78)); }
        Ic::Play => { p.add(Shape::convex_polygon(vec![q(0.3, 0.2), q(0.8, 0.5), q(0.3, 0.8)], c, Stroke::NONE)); }
        Ic::Archive => { p.rect_stroke(Rect::from_min_max(q(0.2, 0.12), q(0.8, 0.88)), 2.0, s(w, c), StrokeKind::Inside); for y in [0.25, 0.4, 0.55] { line(q(0.45, y), q(0.55, y)); } }
        Ic::Image => { p.rect_stroke(Rect::from_min_max(q(0.12, 0.2), q(0.88, 0.8)), 2.5, s(w, c), StrokeKind::Inside); poly(&[q(0.16, 0.74), q(0.42, 0.46), q(0.58, 0.64), q(0.7, 0.52), q(0.86, 0.72)]); }
        Ic::Video => { p.rect_stroke(Rect::from_min_max(q(0.1, 0.25), q(0.9, 0.75)), 2.5, s(w, c), StrokeKind::Inside); p.add(Shape::convex_polygon(vec![q(0.43, 0.38), q(0.62, 0.5), q(0.43, 0.62)], c, Stroke::NONE)); }
        Ic::Desktop => { p.rect_stroke(Rect::from_min_max(q(0.1, 0.18), q(0.9, 0.7)), 2.5, s(w, c), StrokeKind::Inside); line(q(0.5, 0.7), q(0.5, 0.84)); line(q(0.3, 0.84), q(0.7, 0.84)); }
        Ic::Music => { line(q(0.4, 0.74), q(0.4, 0.2)); line(q(0.4, 0.2), q(0.78, 0.12)); line(q(0.78, 0.12), q(0.78, 0.6)); p.circle_stroke(q(0.3, 0.76), r.width() * 0.1, s(w, c)); p.circle_stroke(q(0.68, 0.64), r.width() * 0.1, s(w, c)); }
        Ic::Code => { poly(&[q(0.38, 0.28), q(0.14, 0.5), q(0.38, 0.72)]); poly(&[q(0.62, 0.28), q(0.86, 0.5), q(0.62, 0.72)]); }
        Ic::Doc => { poly(&[q(0.2, 0.12), q(0.2, 0.88), q(0.8, 0.88), q(0.8, 0.34), q(0.58, 0.12), q(0.2, 0.12)]); poly(&[q(0.58, 0.12), q(0.58, 0.34), q(0.8, 0.34)]); }
        Ic::Clock => { p.circle_stroke(q(0.5, 0.5), r.width() * 0.36, s(w, c)); poly(&[q(0.5, 0.28), q(0.5, 0.5), q(0.66, 0.6)]); }
        Ic::Link => { poly(&[q(0.2, 0.7), q(0.7, 0.2)]); poly(&[q(0.4, 0.2), q(0.7, 0.2), q(0.7, 0.5)]); }
    }
}

pub fn tag_color(i: u8) -> Color32 {
    [Color32::from_rgb(235, 80, 80), Color32::from_rgb(240, 150, 50), Color32::from_rgb(230, 200, 60), Color32::from_rgb(80, 190, 100), Color32::from_rgb(70, 140, 240), Color32::from_rgb(170, 100, 230), Color32::from_rgb(150, 150, 160)][(i as usize) % 7]
}
/// Built-in tint for a folder colour id (used when no icon theme provides coloured folders).
pub fn folder_color(cfg: &crate::config::Config, p: &std::path::Path) -> Option<Color32> {
    if cfg.folder_colors.is_empty() { return None; }
    cfg.folder_colors.get(p.to_string_lossy().as_ref()).and_then(|id| crate::themeicons::color_rgb(id))
}

pub const TAG_NAMES: [&str; 7] = ["Red", "Orange", "Yellow", "Green", "Blue", "Purple", "Gray"];

/// Draws the filled folder / file-type glyph used in every view.
pub fn paint_entry(p: &Painter, r: Rect, e: &Entry, pal: &crate::theme::Pal) { paint_entry_c(p, r, e, pal, None) }

/// Like `paint_entry`, with an optional user-chosen folder colour: a back tab, a body and a lighter front lip.
pub fn paint_entry_c(p: &Painter, r: Rect, e: &Entry, pal: &crate::theme::Pal, tint: Option<Color32>) {
    if e.is_dir {
        let w = r.width();
        let base = tint.unwrap_or(pal.folder);
        let body = Rect::from_min_max(pos2(r.left() + w * 0.06, r.top() + w * 0.26), pos2(r.right() - w * 0.06, r.bottom() - w * 0.1));
        let tab = Rect::from_min_max(pos2(body.left(), r.top() + w * 0.14), pos2(body.left() + w * 0.42, body.top() + 2.0));
        p.rect_filled(tab, 3.0, base.gamma_multiply(0.72));
        p.rect_filled(body, 4.0, base.gamma_multiply(0.86));
        let front = Rect::from_min_max(body.min + egui::vec2(0.0, body.height() * 0.14), body.max);
        p.rect_filled(front, 4.0, base);
        p.rect_filled(Rect::from_min_size(front.min + egui::vec2(2.0, 1.0), egui::vec2(front.width() - 4.0, (w * 0.04).max(1.0))), 1.0, Color32::from_white_alpha(45));
        if e.is_link { paint(p, Rect::from_center_size(body.center() + egui::vec2(0.0, 2.0), egui::vec2(w * 0.4, w * 0.4)), Ic::Link, Color32::from_black_alpha(160)); }
        return;
    }
    if let Some((label, col)) = badge_kind(&e.ext) {
        let w = r.width();
        let page = Rect::from_center_size(r.center(), egui::vec2(w * 0.72, w * 0.9));
        p.rect_filled(page, 6.0, col);
        p.rect_filled(Rect::from_min_size(page.min, egui::vec2(page.width(), page.height() * 0.5)), 6.0, Color32::from_white_alpha(18));
        // folded corner
        let f = page.width() * 0.26;
        p.add(Shape::convex_polygon(vec![pos2(page.right() - f, page.top()), pos2(page.right(), page.top() + f), pos2(page.right() - f, page.top() + f)], Color32::from_white_alpha(70), Stroke::NONE));
        let big = w >= 40.0;
        let size = if label.chars().count() == 1 { w * 0.46 } else if w < 28.0 { w * 0.36 } else { w * 0.27 };
        let at = if big { page.center() - egui::vec2(0.0, w * 0.03) } else { page.center() };
        p.text(at, egui::Align2::CENTER_CENTER, label, egui::FontId::new(size, egui::FontFamily::Name("semi".into())), Color32::WHITE);
        if big && label.chars().count() == 1 {
            // the full extension under the big letter, like the label on a real file
            let ext = e.ext.to_uppercase();
            if !ext.is_empty() && ext.chars().count() <= 5 { p.text(pos2(page.center().x, page.bottom() - w * 0.1), egui::Align2::CENTER_CENTER, ext, egui::FontId::new(w * 0.15, egui::FontFamily::Name("semi".into())), Color32::from_white_alpha(210)); }
        }
        return;
    }
    let (ic, col) = match crate::fsx::media_kind(e) {
        Media::Image => (Ic::Image, Color32::from_rgb(90, 170, 240)),
        Media::Video => (Ic::Video, Color32::from_rgb(190, 110, 240)),
        Media::Audio => (Ic::Music, Color32::from_rgb(240, 120, 160)),
        Media::Archive => (Ic::Archive, Color32::from_rgb(220, 180, 70)),
        Media::Code => (Ic::Code, Color32::from_rgb(100, 210, 160)),
        Media::Pdf => (Ic::Doc, Color32::from_rgb(235, 90, 90)),
        Media::Text => (Ic::Doc, pal.muted),
        Media::Other => (Ic::Doc, pal.muted),
    };
    let w = r.width();
    let page = Rect::from_center_size(r.center(), egui::vec2(w * 0.7, w * 0.9));
    p.rect_filled(page, 5.0, pal.press);
    paint(p, Rect::from_center_size(page.center(), egui::vec2(w * 0.4, w * 0.4)), ic, col);
}

/// Word / Excel / PowerPoint style badges (and their OpenDocument cousins).
pub fn office_kind(ext: &str) -> Option<(&'static str, Color32)> {
    match ext {
        "doc" | "docx" | "dot" | "dotx" | "odt" | "rtf" => Some(("W", Color32::from_rgb(43, 110, 214))),
        "xls" | "xlsx" | "xlsm" | "ods" | "csv" => Some(("X", Color32::from_rgb(30, 150, 86))),
        "ppt" | "pptx" | "pps" | "ppsx" | "odp" => Some(("P", Color32::from_rgb(220, 86, 44))),
        _ => None,
    }
}

/// Coloured "document" badges: Office files plus the formats people look for by eye (PDF, archives, text, Markdown).
pub fn badge_kind(ext: &str) -> Option<(&'static str, Color32)> {
    if let Some(k) = office_kind(ext) { return Some(k); }
    match ext {
        "pdf" => Some(("PDF", Color32::from_rgb(222, 62, 58))),
        "zip" | "7z" | "rar" | "xz" | "bz2" | "zst" | "iso" => Some(("ZIP", Color32::from_rgb(214, 160, 40))),
        "tar" | "gz" | "tgz" => Some(("TAR", Color32::from_rgb(214, 160, 40))),
        "md" | "markdown" => Some(("MD", Color32::from_rgb(84, 104, 140))),
        "txt" | "log" => Some(("TXT", Color32::from_rgb(112, 122, 134))),
        "epub" | "mobi" => Some(("E", Color32::from_rgb(120, 90, 200))),
        _ => None,
    }
}

#[cfg(test)]
mod badge_tests {
    use super::*;
    #[test]
    fn badges_cover_the_common_documents() {
        for (ext, label) in [("docx", "W"), ("xlsx", "X"), ("pptx", "P"), ("odt", "W"), ("pdf", "PDF"), ("zip", "ZIP"), ("md", "MD"), ("txt", "TXT")] {
            assert_eq!(badge_kind(ext).map(|b| b.0), Some(label), "{ext}");
        }
        assert!(badge_kind("png").is_none() && badge_kind("").is_none());
        // office_kind keeps its narrow meaning (used for Office-only behaviour elsewhere)
        assert!(office_kind("pdf").is_none());
    }
}
