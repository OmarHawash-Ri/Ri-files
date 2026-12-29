// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Folder icons from the system icon theme (KDE: `kdeglobals [Icons] Theme=`), including its coloured folder variants
//! (`folder-blue`, `folder-purple-music` …) and special-folder kinds (Downloads, Music, Videos …). SVGs are rasterized on demand.
use eframe::egui::{self, Color32};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

/// Colour ids used by themes such as Papirus / Reversal / ObsidianIcons, with a swatch colour for menus and the built-in fallback.
pub const COLORS: [(&str, [u8; 3]); 30] = [
    ("red", [229, 57, 53]), ("coral", [255, 112, 90]), ("orange", [251, 140, 0]), ("amber", [255, 179, 0]), ("yellow", [250, 215, 40]), ("lime", [175, 210, 50]),
    ("lightgreen", [120, 200, 80]), ("green", [30, 160, 80]), ("emerald", [0, 120, 80]), ("mint", [70, 220, 170]), ("teal", [0, 150, 150]), ("cyan", [0, 200, 230]),
    ("sky", [100, 190, 255]), ("blue", [30, 120, 240]), ("navy", [30, 60, 160]), ("indigo", [85, 70, 220]), ("violet", [140, 100, 240]), ("purple", [170, 70, 210]),
    ("magenta", [220, 40, 170]), ("pink", [250, 110, 170]), ("rose", [235, 60, 100]), ("maroon", [140, 30, 50]), ("brown", [140, 90, 55]), ("tan", [205, 170, 125]),
    ("gold", [200, 160, 40]), ("olive", [120, 125, 40]), ("grey", [140, 142, 152]), ("slate", [95, 115, 135]), ("charcoal", [60, 62, 70]), ("white", [235, 235, 240]),
];

fn rgb_to_hsl(c: [u8; 3]) -> (f32, f32, f32) {
    let (r, g, b) = (c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    if mx == mn { return (0.0, 0.0, l); }
    let d = mx - mn;
    let s = if l > 0.5 { d / (2.0 - mx - mn) } else { d / (mx + mn) };
    let h = if mx == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 } / 6.0;
    (h, s, l)
}
fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let f = |mut t: f32| { if t < 0.0 { t += 1.0 } if t > 1.0 { t -= 1.0 } let v = if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t } else if t < 0.5 { q } else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 } else { p }; (v.clamp(0.0, 1.0) * 255.0).round() as u8 };
    [f(h + 1.0 / 3.0), f(h), f(h - 1.0 / 3.0)]
}

/// Recolours a rasterised folder icon to `target`: every pixel takes the target hue, keeping its own lightness shading,
/// so each swatch gives a clearly different folder whatever the icon theme ships.
fn tint_image(img: &mut egui::ColorImage, target: [u8; 3]) {
    let (th, ts, tl) = rgb_to_hsl(target);
    for px in img.pixels_mut().iter_mut() {
        let [r, g, b, a] = px.to_srgba_unmultiplied();
        if a == 0 { continue; }
        let (_, s, l) = rgb_to_hsl([r, g, b]);
        let ns = (s * (ts / 0.8)).clamp(0.0, 1.0).max(if s > 0.15 { ts * 0.6 } else { 0.0 });
        let nl = (l + (tl - 0.5) * 0.55).clamp(0.0, 1.0);
        let [nr, ng, nb] = hsl_to_rgb(th, ns, nl);
        *px = Color32::from_rgba_unmultiplied(nr, ng, nb, a);
    }
}

pub fn color_rgb(id: &str) -> Option<Color32> { COLORS.iter().find(|(n, _)| *n == id).map(|(_, c)| Color32::from_rgb(c[0], c[1], c[2])) }

fn kind_names(kind: &str) -> &'static [&'static str] {
    match kind {
        "download" => &["download", "downloads"], "documents" => &["documents"], "pictures" => &["pictures", "images", "image"], "music" => &["music"],
        "videos" => &["videos", "video"], "desktop" => &["desktop"], "publicshare" => &["publicshare", "public"], "templates" => &["templates"],
        "games" => &["games"], "projects" => &["projects"], "code" => &["code", "development"], "development" => &["development", "code"], "temp" => &["temp"], "cloud" => &["cloud"],
        _ => &[],
    }
}

/// Which special kind a folder is (by XDG location, else by its plain name directly under the user's home).
pub fn kind_of(path: &Path) -> Option<&'static str> {
    let is = |d: Option<PathBuf>| d.map(|d| d == path).unwrap_or(false);
    if is(dirs::download_dir()) { return Some("download"); }
    if is(dirs::document_dir()) { return Some("documents"); }
    if is(dirs::picture_dir()) { return Some("pictures"); }
    if is(dirs::audio_dir()) { return Some("music"); }
    if is(dirs::video_dir()) { return Some("videos"); }
    if is(dirs::desktop_dir()) { return Some("desktop"); }
    if is(dirs::public_dir()) { return Some("publicshare"); }
    if is(dirs::template_dir()) { return Some("templates"); }
    if path.parent() == dirs::home_dir().as_deref() || path.parent().map(|p| p.parent() == dirs::home_dir().as_deref()).unwrap_or(false) {
        match path.file_name()?.to_string_lossy().to_lowercase().as_str() {
            "games" => return Some("games"), "projects" => return Some("projects"), "code" | "src" => return Some("code"),
            "dev" | "development" => return Some("development"), "tmp" | "temp" => return Some("temp"), _ => {}
        }
    }
    None
}

struct Dir { path: PathBuf, scalable: bool, size: u32 }

pub struct ThemeIcons {
    pub enabled: bool,
    pub theme: String,
    dirs: Vec<Dir>,
    found: HashMap<String, Option<PathBuf>>,
    tex: HashMap<(PathBuf, u32), Option<egui::TextureHandle>>,
    /// Colour ids the active theme actually has a folder for.
    pub colors: Vec<&'static str>,
}

fn icon_roots() -> Vec<PathBuf> {
    let mut v = vec![];
    if let Some(d) = dirs::data_dir() { v.push(d.join("icons")); }
    if let Some(h) = dirs::home_dir() { v.push(h.join(".icons")); }
    v.push("/usr/local/share/icons".into());
    v.push("/usr/share/icons".into());
    v
}

fn system_theme() -> Option<String> {
    let txt = std::fs::read_to_string(dirs::config_dir()?.join("kdeglobals")).ok()?;
    let mut in_icons = false;
    for l in txt.lines() {
        let l = l.trim();
        if l.starts_with('[') { in_icons = l == "[Icons]"; } else if in_icons { if let Some(v) = l.strip_prefix("Theme=") { return Some(v.trim().to_string()); } }
    }
    None
}

impl ThemeIcons {
    pub fn new(enabled: bool) -> ThemeIcons {
        let theme = system_theme().unwrap_or_default();
        let mut t = ThemeIcons { enabled, theme: theme.clone(), dirs: vec![], found: HashMap::new(), tex: HashMap::new(), colors: vec![] };
        if !theme.is_empty() {
            t.load_chain(&theme);
            t.colors = COLORS.iter().map(|(n, _)| *n).collect();
            if t.find("folder").is_none() { t.dirs.clear(); t.found.clear(); }
        }
        t
    }

    pub fn available(&self) -> bool { self.enabled && !self.dirs.is_empty() }

    fn load_chain(&mut self, name: &str) {
        let roots = icon_roots();
        let mut queue = vec![name.to_string()];
        let mut seen: Vec<String> = vec![];
        while !queue.is_empty() {
            let n = queue.remove(0);
            if seen.contains(&n) { continue; }
            seen.push(n.clone());
            let Some(root) = roots.iter().map(|r| r.join(&n)).find(|p| p.join("index.theme").is_file()) else { continue };
            let Ok(txt) = std::fs::read_to_string(root.join("index.theme")) else { continue };
            let (mut dirs_list, mut sect, mut inherits) = (vec![], String::new(), vec![]);
            let mut ctx: HashMap<String, (String, u32, String)> = HashMap::new();
            for l in txt.lines() {
                let l = l.trim();
                if let Some(s) = l.strip_prefix('[').and_then(|s| s.strip_suffix(']')) { sect = s.to_string(); continue; }
                let Some((k, v)) = l.split_once('=') else { continue };
                if sect == "Icon Theme" {
                    if k == "Directories" || k == "ScaledDirectories" { dirs_list.extend(v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty())); }
                    if k == "Inherits" { inherits = v.split(',').map(|s| s.trim().to_string()).collect(); }
                } else {
                    let e = ctx.entry(sect.clone()).or_insert((String::new(), 0, String::new()));
                    match k { "Context" => e.0 = v.to_lowercase(), "Size" => e.1 = v.parse().unwrap_or(0), "Type" => e.2 = v.to_lowercase(), _ => {} }
                }
            }
            for d in dirs_list {
                let (c, size, ty) = ctx.get(&d).cloned().unwrap_or_default();
                if c == "places" || d.starts_with("places") || d.contains("/places") {
                    let p = root.join(&d);
                    if p.is_dir() { self.dirs.push(Dir { path: p, scalable: ty == "scalable" || d.contains("scalable"), size }); }
                }
            }
            queue.extend(inherits);
        }
        if !seen.iter().any(|s| s == "hicolor") { self.load_chain_one("hicolor"); }
    }
    fn load_chain_one(&mut self, _n: &str) {}

    fn find(&mut self, name: &str) -> Option<PathBuf> {
        if let Some(r) = self.found.get(name) { return r.clone(); }
        let mut best: Option<(bool, u32, PathBuf)> = None;
        for d in &self.dirs {
            for ext in ["svg", "png"] {
                let p = d.path.join(format!("{name}.{ext}"));
                if p.is_file() {
                    let cand = (d.scalable || ext == "svg", d.size, p);
                    // earlier directories (the theme itself) win; within one theme prefer scalable
                    if best.is_none() { best = Some(cand); }
                    break;
                }
            }
            if best.is_some() { break; }
        }
        let r = best.map(|b| b.2);
        self.found.insert(name.to_string(), r.clone());
        r
    }

    /// Icon file for a folder: `folder-<colour>-<kind>` → `folder-<colour>` (colour chosen), else `folder-<kind>` → `folder`.
    fn folder_file(&mut self, path: &Path, color: Option<&str>) -> Option<PathBuf> {
        if Some(path) == dirs::home_dir().as_deref() { if let Some(f) = self.find("user-home") { return Some(f); } }
        let kind = kind_of(path);
        let kinds: &[&str] = kind.map(kind_names).unwrap_or(&[]);
        let mut cands: Vec<String> = vec![];
        if let Some(c) = color { for k in kinds { cands.push(format!("folder-{c}-{k}")); } cands.push(format!("folder-{c}")); }
        for k in kinds { cands.push(format!("folder-{k}")); }
        if let (None, Some(k)) = (color, kind) { cands.push(format!("folder-{k}")); }
        cands.push("folder".into());
        cands.into_iter().find_map(|n| self.find(&n))
    }

    pub fn folder(&mut self, ctx: &egui::Context, path: &Path, color: Option<&str>, px: f32) -> Option<egui::TextureHandle> {
        if !self.available() { return None; }
        if let Some(id) = color {
            if let Some(c) = COLORS.iter().find(|(n, _)| *n == id).map(|c| c.1) {
                let f = self.folder_file(path, None)?;
                return self.texture_tinted(ctx, f, px, id, c);
            }
        }
        let f = self.folder_file(path, color)?;
        self.texture(ctx, f, px)
    }

    fn texture_tinted(&mut self, ctx: &egui::Context, file: PathBuf, px: f32, id: &str, rgb: [u8; 3]) -> Option<egui::TextureHandle> {
        let bucket = [24u32, 32, 48, 64, 96, 128, 192, 256].into_iter().find(|b| *b as f32 >= px).unwrap_or(256);
        let key = (PathBuf::from(format!("{}#{id}", file.display())), bucket);
        if let Some(t) = self.tex.get(&key) { return t.clone(); }
        let h = rasterize(&file, bucket).map(|mut i| { tint_image(&mut i, rgb); ctx.load_texture(format!("{}@{bucket}", key.0.display()), i, egui::TextureOptions::LINEAR) });
        self.tex.insert(key, h.clone());
        h
    }

    /// Icon of an application: an absolute file path or a theme icon name from its .desktop `Icon=`.
    pub fn app_icon(&mut self, ctx: &egui::Context, icon: &str, px: f32) -> Option<egui::TextureHandle> {
        if icon.is_empty() { return None; }
        if icon.starts_with('/') { let f = PathBuf::from(icon); return if f.is_file() { self.texture(ctx, f, px) } else { None }; }
        let f = self.find(icon).or_else(|| self.pixmap_icon(icon))?;
        self.texture(ctx, f, px)
    }

    fn pixmap_icon(&mut self, name: &str) -> Option<PathBuf> {
        for d in ["/usr/share/pixmaps", "/var/lib/flatpak/exports/share/icons/hicolor/scalable/apps", "/var/lib/snapd/desktop/icons"] {
            for ext in ["svg", "png", "xpm"] { let p = Path::new(d).join(format!("{name}.{ext}")); if p.is_file() && ext != "xpm" { return Some(p); } }
        }
        let hi = Path::new("/usr/share/icons/hicolor");
        for sz in ["scalable", "256x256", "128x128", "64x64", "48x48"] { for ext in ["svg", "png"] { let p = hi.join(sz).join("apps").join(format!("{name}.{ext}")); if p.is_file() { return Some(p); } } }
        None
    }

    /// Any named icon from the theme (e.g. `user-trash`).
    pub fn named(&mut self, ctx: &egui::Context, name: &str, px: f32) -> Option<egui::TextureHandle> {
        if !self.available() { return None; }
        let f = self.find(name)?;
        self.texture(ctx, f, px)
    }

    fn texture(&mut self, ctx: &egui::Context, file: PathBuf, px: f32) -> Option<egui::TextureHandle> {
        let bucket = [24u32, 32, 48, 64, 96, 128, 192, 256].into_iter().find(|b| *b as f32 >= px).unwrap_or(256);
        if let Some(t) = self.tex.get(&(file.clone(), bucket)) { return t.clone(); }
        let img = rasterize(&file, bucket);
        let h = img.map(|i| ctx.load_texture(format!("{}@{bucket}", file.display()), i, egui::TextureOptions::LINEAR));
        self.tex.insert((file, bucket), h.clone());
        h
    }
}

fn rasterize(file: &Path, px: u32) -> Option<egui::ColorImage> {
    let data = std::fs::read(file).ok()?;
    if file.extension().map(|e| e == "svg").unwrap_or(false) {
        let tree = resvg::usvg::Tree::from_data(&data, &resvg::usvg::Options::default(), &Default::default()).ok()?;
        let s = tree.size();
        let scale = px as f32 / s.width().max(s.height());
        let (w, h) = (((s.width() * scale).ceil() as u32).max(1), ((s.height() * scale).ceil() as u32).max(1));
        let mut pm = resvg::tiny_skia::Pixmap::new(w, h)?;
        resvg::render(&tree, resvg::tiny_skia::Transform::from_scale(scale, scale), &mut pm.as_mut());
        Some(egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], pm.data()))
    } else {
        let img = image::load_from_memory(&data).ok()?.to_rgba8();
        Some(egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw()))
    }
}
