// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Design tokens, borrowed from rustyfiles (MIT): near-black surfaces, white-alpha hover/selection, an accent pill,
//! 8px radii, Bricolage Grotesque type — and no outlines anywhere: depth comes from tone, not borders.
use eframe::egui::{self, pos2, Color32, FontFamily, RichText};
use std::sync::Arc;

pub const RADIUS: u8 = 8;
pub const RADIUS_SM: u8 = 6;
pub const ROW_H: f32 = 30.0;
pub const TITLEBAR_H: f32 = 40.0;
pub const WINDOW_R: u8 = 12;

#[derive(Clone, Copy)]
pub struct Pal {
    /// The window itself (also sidebar, title bar and status bar sit directly on it).
    pub bg: Color32,
    /// Same as `bg`: chrome never paints its own background.
    pub panel: Color32,
    /// The raised content card the file list lives in.
    pub content: Color32,
    /// Opaque surface for menus, dialogs, floating panels.
    pub card: Color32,
    /// Fill of text inputs.
    pub input: Color32,
    /// Quiet wash for chips, pills and buttons.
    pub surface: Color32,
    pub hover: Color32,
    pub press: Color32,
    pub sel: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub accent: Color32,
    pub folder: Color32,
    pub light: bool,
    /// Liquid glass panes (see `glass`), with their frost and edge refraction.
    pub glass: bool,
    pub frost: f32,
    pub refract: f32,
}

fn white(a: u8) -> Color32 { Color32::from_white_alpha(a) }
fn black(a: u8) -> Color32 { Color32::from_black_alpha(a) }

pub fn pal(accent: [u8; 3], light: bool) -> Pal {
    let accent = Color32::from_rgb(accent[0], accent[1], accent[2]);
    if light {
        Pal { bg: Color32::from_rgb(0xF3, 0xF3, 0xF3), panel: Color32::from_rgb(0xF3, 0xF3, 0xF3), content: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0xD2), card: Color32::from_rgb(0xFB, 0xFA, 0xF9),
            input: Color32::from_rgb(0xFF, 0xFF, 0xFF), surface: black(10), hover: black(10), press: black(18), sel: black(15), text: black(230), muted: black(158), faint: black(115),
            accent, folder: Color32::from_rgb(0xE8, 0xA3, 0x3A), light, glass: false, frost: 0.0, refract: 0.0 }
    } else {
        // warm near-black with a soft glow behind it (see `glow`); cards are opaque enough to read on, translucent enough to show it
        Pal { bg: Color32::from_rgb(0x17, 0x14, 0x12), panel: Color32::from_rgb(0x17, 0x14, 0x12), content: Color32::from_rgba_unmultiplied(0x0C, 0x0B, 0x0A, 0xD2), card: Color32::from_rgb(0x26, 0x22, 0x20),
            input: Color32::from_rgb(0x1B, 0x18, 0x16), surface: white(13), hover: white(16), press: white(26), sel: white(22), text: white(240), muted: white(179), faint: white(120),
            accent, folder: Color32::from_rgb(0xEC, 0xA3, 0x3D), light, glass: false, frost: 0.0, refract: 0.0 }
    }
}

/// The palette for these settings: accent, light/dark/dark-gray, pane opacity and glass.
pub fn pal_for(cfg: &crate::config::Config, light: bool) -> Pal {
    let mut p = pal(cfg.accent, light);
    if !light && cfg.theme == "gray" {
        p.bg = Color32::from_rgb(0x23, 0x25, 0x29);
        p.panel = p.bg;
        p.content = Color32::from_rgba_unmultiplied(0x1B, 0x1D, 0x21, 0xD8);
        p.card = Color32::from_rgb(0x2D, 0x30, 0x36);
        p.input = Color32::from_rgb(0x24, 0x27, 0x2C);
    }
    let glass = cfg.glass;
    // glass panes need a thinner wash, or there is nothing to see through them
    let a = cfg.panel_opacity.clamp(0.2, 1.0) * if glass { 0.72 } else { 1.0 };
    let [r, g, b, _] = p.content.to_srgba_unmultiplied();
    p.content = Color32::from_rgba_unmultiplied(r, g, b, (a * 255.0).round() as u8);
    p.glass = glass;
    p.frost = cfg.glass_frost;
    p.refract = cfg.glass_refraction;
    p
}

/// Readable text colour on top of an accent fill (rustyfiles uses dark text on light accents).
pub fn on(c: Color32) -> Color32 {
    let l = 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    if l > 140.0 { Color32::from_black_alpha(235) } else { Color32::WHITE }
}

/// True when the text engine can actually read this font. egui aborts the whole app on a font it cannot parse,
/// so every font is checked here before it is installed.
pub fn font_ok(bytes: &[u8], index: u32) -> bool { harfrust::Font::new(harfrust::font::Blob::from(bytes.to_vec()), index).is_some() }

pub trait Semi { fn semi(self) -> RichText; }
impl Semi for RichText { fn semi(self) -> RichText { self.family(FontFamily::Name("semi".into())) } }

/// Bundled fonts: IBM Plex Sans (SIL OFL), one designed family for Latin, Cyrillic, Greek, Hebrew, Arabic, Thai and Devanagari,
/// all at the same weight (Medium; SemiBold for emphasis) so mixed-script names look like one typeface.
/// Scripts it does not cover (CJK, Indic, Georgian, Armenian…) come from system fonts loaded on demand, then egui's built-in fonts.
pub fn base_fonts() -> egui::FontDefinitions {
    let mut f = egui::FontDefinitions::default();
    let add = |f: &mut egui::FontDefinitions, name: &str, bytes: &'static [u8]| { f.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(bytes))); };
    add(&mut f, "plex", include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf"));
    add(&mut f, "plex-semi", include_bytes!("../assets/fonts/IBMPlexSans-SemiBold.ttf"));
    add(&mut f, "plex-he", include_bytes!("../assets/fonts/IBMPlexSansHebrew-Medium.ttf"));
    add(&mut f, "plex-he-semi", include_bytes!("../assets/fonts/IBMPlexSansHebrew-SemiBold.ttf"));
    add(&mut f, "plex-ar", include_bytes!("../assets/fonts/IBMPlexSansArabic-Medium.ttf"));
    add(&mut f, "plex-ar-semi", include_bytes!("../assets/fonts/IBMPlexSansArabic-SemiBold.ttf"));
    add(&mut f, "plex-th", include_bytes!("../assets/fonts/IBMPlexSansThai-Medium.ttf"));
    add(&mut f, "plex-dv", include_bytes!("../assets/fonts/IBMPlexSansDevanagari-Medium.ttf"));
    let fallback: Vec<String> = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let body = ["plex", "plex-he", "plex-ar", "plex-th", "plex-dv"].map(String::from);
    let prop = f.families.get_mut(&FontFamily::Proportional).unwrap();
    for (k, n) in body.iter().enumerate() { prop.insert(k, n.clone()); }
    let mut semi: Vec<String> = ["plex-semi", "plex-he-semi", "plex-ar-semi", "plex-th", "plex-dv", "plex"].map(String::from).to_vec();
    semi.extend(fallback.iter().cloned());
    f.families.insert(FontFamily::Name("semi".into()), semi);
    f
}

pub fn apply(ctx: &egui::Context, p: &Pal, scale: f32) {
    let mut v = if p.light { egui::Visuals::light() } else { egui::Visuals::dark() };
    let none = egui::Stroke::NONE;
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = p.card;
    v.extreme_bg_color = p.input;
    v.faint_bg_color = p.surface;
    v.override_text_color = Some(p.text);
    v.window_stroke = none;
    v.window_corner_radius = egui::CornerRadius::same(WINDOW_R + 2);
    v.menu_corner_radius = egui::CornerRadius::same(10);
    v.selection.bg_fill = p.accent.gamma_multiply(0.40);
    v.selection.stroke = egui::Stroke::new(1.0, p.text);
    v.hyperlink_color = p.accent;
    v.text_cursor.stroke = egui::Stroke::new(1.5, p.accent);
    let r = egui::CornerRadius::same(RADIUS);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r; w.bg_stroke = none; w.fg_stroke = egui::Stroke::new(1.0, p.text); w.expansion = 0.0;
    }
    v.widgets.noninteractive.bg_fill = Color32::TRANSPARENT;
    v.widgets.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.inactive.bg_fill = p.surface;
    v.widgets.inactive.weak_bg_fill = p.surface;
    v.widgets.hovered.bg_fill = p.hover;
    v.widgets.hovered.weak_bg_fill = p.hover;
    v.widgets.active.bg_fill = p.press;
    v.widgets.active.weak_bg_fill = p.press;
    v.widgets.open.bg_fill = p.hover;
    v.widgets.open.weak_bg_fill = p.hover;
    let shadow = |blur: u8, a: u8| egui::Shadow { offset: [0, 8], blur, spread: 0, color: Color32::from_black_alpha(a) };
    v.popup_shadow = shadow(28, if p.light { 40 } else { 110 });
    v.window_shadow = shadow(36, if p.light { 40 } else { 130 });
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        s.spacing.menu_margin = egui::Margin::same(6);
        s.spacing.scroll = egui::style::ScrollStyle::floating();
        s.interaction.tooltip_delay = 0.4;
        use egui::{FontId, TextStyle};
        s.text_styles.insert(TextStyle::Body, FontId::new(14.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Button, FontId::new(14.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Small, FontId::new(12.0, FontFamily::Proportional));
        s.text_styles.insert(TextStyle::Heading, FontId::new(18.0, FontFamily::Name("semi".into())));
    });
    ctx.set_zoom_factor(scale.clamp(0.7, 2.0));
}

/// The named background mixes: key, label and the colours it is made of.
pub const MIXES: [(&str, &str, [[u8; 3]; 3]); 7] = [
    ("ri", "Ri glow", [[222, 112, 24], [60, 76, 150], [150, 60, 40]]),
    ("aurora", "Aurora", [[30, 200, 140], [110, 70, 220], [20, 140, 200]]),
    ("ocean", "Ocean", [[20, 120, 220], [10, 170, 170], [50, 60, 160]]),
    ("sunset", "Sunset", [[240, 90, 60], [140, 50, 170], [240, 160, 40]]),
    ("forest", "Forest", [[60, 150, 70], [20, 100, 110], [160, 150, 40]]),
    ("grape", "Grape", [[150, 60, 210], [220, 50, 140], [70, 60, 190]]),
    ("graphite", "Graphite", [[120, 125, 135], [70, 75, 90], [100, 100, 100]]),
];

/// The background as a 3x3 colour grid (row by row, top left first).
pub type Grid = [[[f32; 3]; 3]; 3];

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] { [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t) }

/// The colours of the chosen mix.
fn colours(cfg: &crate::config::Config) -> Vec<[f32; 3]> {
    let list: Vec<[u8; 3]> = if cfg.bg_mix == "custom" { vec![cfg.bg_a, cfg.bg_b] } else { MIXES.iter().find(|m| m.0 == cfg.bg_mix).unwrap_or(&MIXES[0]).2.to_vec() };
    list.into_iter().map(|c| c.map(|v| v as f32)).collect()
}

/// The two leading colours at time `secs`: fixed, or fading on through the mix.
pub fn leading(cfg: &crate::config::Config, secs: f64) -> [[f32; 3]; 2] {
    let c = colours(cfg);
    let n = c.len();
    let phase = if cfg.bg_fade { secs / cfg.bg_fade_secs.max(1.0) as f64 } else { 0.0 };
    let (i, t) = ((phase.floor() as usize) % n, phase.fract() as f32);
    let t = t * t * (3.0 - 2.0 * t);
    [mix(c[i], c[(i + 1) % n], t), mix(c[(i + 1) % n], c[(i + 2) % n], t)]
}

/// The background for these settings at time `secs`.
pub fn grid(cfg: &crate::config::Config, light: bool, secs: f64) -> Grid {
    let rgb = |r: u8, g: u8, b: u8| [r as f32, g as f32, b as f32];
    if cfg.bg_mix == "ri" && !cfg.bg_fade {
        // the original hand-picked looks: warm amber and cool blue on black, peach to lilac on white
        return if light {
            let (tl, tr, br, bl) = (rgb(0xFB, 0xEA, 0xDD), rgb(0xEC, 0xE8, 0xF6), rgb(0xE4, 0xEC, 0xF7), rgb(0xF7, 0xE8, 0xEA));
            let m = |a, b| mix(a, b, 0.5);
            [[tl, m(tl, tr), tr], [m(tl, bl), m(m(tl, tr), m(bl, br)), m(tr, br)], [bl, m(bl, br), br]]
        } else {
            [[rgb(0x20, 0x17, 0x12), rgb(0x33, 0x20, 0x11), rgb(0x6A, 0x38, 0x12)],
             [rgb(0x17, 0x13, 0x11), rgb(0x1E, 0x16, 0x11), rgb(0x42, 0x28, 0x12)],
             [rgb(0x12, 0x10, 0x0F), rgb(0x16, 0x14, 0x1A), rgb(0x22, 0x2A, 0x4C)]]
        };
    }
    let [a, b] = leading(cfg, secs);
    let base = if light { rgb(0xF6, 0xF4, 0xF3) } else { rgb(0x13, 0x11, 0x11) };
    let k = if light { 0.55 } else { 1.0 };
    let w = |c: [f32; 3], s: f32| mix(base, c, s * k);
    [[w(a, 0.10), w(a, 0.20), w(a, 0.48)],
     [w(a, 0.04), w(mix(a, b, 0.5), 0.10), w(mix(a, b, 0.5), 0.28)],
     [w(b, 0.03), w(b, 0.14), w(b, 0.38)]]
}

fn col(c: [f32; 3], alpha: f32) -> Color32 { Color32::from_rgba_unmultiplied(c[0].round() as u8, c[1].round() as u8, c[2].round() as u8, (alpha * 255.0).round() as u8) }

/// Paints the colour grid over the rounded window, at `alpha` so the desktop can show through.
pub fn background(painter: &egui::Painter, rect: egui::Rect, radius: f32, g: &Grid, alpha: f32) {
    use egui::epaint::{Mesh, Vertex, WHITE_UV};
    let colour_at = |p: egui::Pos2| {
        let (u, v) = (((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0) * 2.0, ((p.y - rect.top()) / rect.height()).clamp(0.0, 1.0) * 2.0);
        let (ci, ri) = ((u.floor() as usize).min(1), (v.floor() as usize).min(1));
        let (fu, fv) = (u - ci as f32, v - ri as f32);
        col(mix(mix(g[ri][ci], g[ri][ci + 1], fu), mix(g[ri + 1][ci], g[ri + 1][ci + 1], fu), fv), alpha)
    };
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    // horizontal strips, finer through the rounded corners, with a half-pixel soft edge on the arcs
    let mut ys: Vec<(f32, f32)> = Vec::new(); // (y, inset from the sides)
    const ARC: usize = 8;
    const MID: usize = 12;
    if r > 0.0 { for i in 0..ARC { let a = i as f32 / ARC as f32 * std::f32::consts::FRAC_PI_2; ys.push((rect.top() + r - r * a.cos(), r - r * a.sin())); } }
    for i in 0..=MID { ys.push((rect.top() + r + (rect.height() - 2.0 * r) * i as f32 / MID as f32, 0.0)); }
    if r > 0.0 { for i in (0..ARC).rev() { let a = i as f32 / ARC as f32 * std::f32::consts::FRAC_PI_2; ys.push((rect.bottom() - r + r * a.cos(), r - r * a.sin())); } }
    const N: usize = 12;
    let mut mesh = Mesh::default();
    for &(y, inset) in &ys {
        let (l, rt) = (rect.left() + inset, rect.right() - inset);
        let soft = if inset > 0.0 { 0.5 } else { 0.0 };
        mesh.vertices.push(Vertex { pos: pos2(l - soft, y), uv: WHITE_UV, color: if soft > 0.0 { Color32::TRANSPARENT } else { colour_at(pos2(l, y)) } });
        for ix in 0..=N {
            let p = pos2(l + soft + (rt - l - 2.0 * soft) * ix as f32 / N as f32, y);
            mesh.vertices.push(Vertex { pos: p, uv: WHITE_UV, color: colour_at(p) });
        }
        mesh.vertices.push(Vertex { pos: pos2(rt + soft, y), uv: WHITE_UV, color: if soft > 0.0 { Color32::TRANSPARENT } else { colour_at(pos2(rt, y)) } });
    }
    let w = (N + 3) as u32;
    for row in 0..ys.len() as u32 - 1 {
        for i in 0..w - 1 {
            let a = row * w + i;
            mesh.indices.extend_from_slice(&[a, a + 1, a + w + 1, a, a + w + 1, a + w]);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// Soft colour orbs behind the glass panes: without something under them there is nothing to bend.
pub fn orbs(painter: &egui::Painter, rect: egui::Rect, colours: [[f32; 3]; 2], light: bool, alpha: f32) {
    use egui::epaint::{Mesh, Vertex, WHITE_UV};
    let side = rect.width().min(rect.height());
    let strength = alpha * if light { 0.34 } else { 0.42 };
    for (x, y, rad, which) in [(0.19, 0.30, 0.24, 0), (0.55, 0.72, 0.27, 1), (0.78, 0.27, 0.19, 1), (0.30, 0.82, 0.16, 0)] {
        let c = pos2(rect.left() + rect.width() * x, rect.top() + rect.height() * y);
        let mut mesh = Mesh::default();
        const SEG: u32 = 40;
        mesh.vertices.push(Vertex { pos: c, uv: WHITE_UV, color: col(colours[which], strength) });
        for (ring, a) in [(0.72, strength * 0.8), (1.0, 0.0)] {
            for i in 0..SEG {
                let t = i as f32 / SEG as f32 * std::f32::consts::TAU;
                mesh.vertices.push(Vertex { pos: c + egui::vec2(t.cos(), t.sin()) * (side * rad * ring), uv: WHITE_UV, color: col(colours[which], a) });
            }
        }
        for i in 0..SEG {
            let j = (i + 1) % SEG;
            mesh.indices.extend_from_slice(&[0, 1 + i, 1 + j, 1 + i, 1 + SEG + i, 1 + SEG + j, 1 + i, 1 + SEG + j, 1 + j]);
        }
        painter.add(egui::Shape::mesh(mesh));
    }
}
