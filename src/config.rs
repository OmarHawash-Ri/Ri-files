// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, fs, path::PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct WebBookmark {
    pub title: String,
    pub url: String,
    pub collection: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct SavedLayout {
    pub mode: String,
    pub paths: Vec<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Config {
    pub accent: [u8; 3],
    pub light: bool,
    /// "dark", "light" or "system" (follows the desktop).
    pub theme: String,
    pub show_hidden: bool,
    pub folders_first: bool,
    pub view: String,
    pub icon_size: f32,
    pub sort_key: String,
    pub sort_asc: bool,
    pub confirm_trash: bool,
    pub single_click: bool,
    pub preview_pane: bool,
    pub terminal: String,
    pub conflict: String,
    pub verify_copy: bool,
    pub speed_limit_mb: u32,
    pub pinned: Vec<String>,
    pub tags: HashMap<String, u8>,
    pub tabs: Vec<String>,
    pub tabs_right: Vec<String>,
    pub split: bool,
    pub recent: Vec<String>,
    pub recent_files: Vec<String>,
    pub sessions: HashMap<String, Vec<String>>,
    pub remotes: Vec<String>,
    pub ui_scale: f32,
    pub sidebar_w: f32,
    pub preview_w: f32,
    pub win: [f32; 2],
    pub group_by: String,
    pub actions: Vec<[String; 2]>,
    pub shortcuts: HashMap<String, String>,
    pub folder_colors: HashMap<String, String>,
    pub use_theme_icons: bool,
    /// Toolbar buttons and sidebar sections the user hid in Settings > Layout.
    pub hidden_ui: Vec<String>,
    /// Hebrew/Arabic names hide their extension (shown in the Type column and by the icon) unless this is on.
    pub show_ext_rtl: bool,
    /// Background colour mix: a key of `theme::MIXES`, or "custom" (`bg_a` to `bg_b`).
    pub bg_mix: String,
    pub bg_a: [u8; 3],
    pub bg_b: [u8; 3],
    /// Slowly fade the background from one colour of the mix to the next.
    pub bg_fade: bool,
    pub bg_fade_secs: f32,
    pub window_opacity: f32,
    pub panel_opacity: f32,
    pub glass: bool,
    pub glass_frost: f32,
    pub glass_refraction: f32,
    /// Multi-pane layout: "single", "two_cols", "two_rows", "three", "four".
    pub pane_layout: String,
    pub saved_layouts: HashMap<String, SavedLayout>,
    pub web_bookmarks: Vec<WebBookmark>,
    pub folder_emblems: HashMap<String, String>,
    pub throw_to_trash: bool,
    pub bg_image: String,
    pub bg_image_opacity: f32,
    /// Order of sidebar sections: "pinned", "drives", "bookmarks", "network", "cloud", "tags", "trash".
    pub sidebar_order: Vec<String>,
    /// "compact", "normal", "comfortable".
    pub sidebar_density: String,
    /// False until the first-run welcome is finished or skipped. A settings file from before it existed counts as done.
    #[serde(default = "yes")]
    pub welcome_done: bool,
    pub user_name: String,
    /// A key from the welcome's "what kind of person are you", or empty.
    pub user_kind: String,
}

fn yes() -> bool { true }

impl Default for Config {
    fn default() -> Self {
        Config {
            accent: [255, 106, 26], light: false, theme: "dark".into(), show_hidden: false, folders_first: true, view: "details".into(), icon_size: 96.0,
            sort_key: "name".into(), sort_asc: true, confirm_trash: false, single_click: false, preview_pane: false, terminal: String::new(),
            conflict: "ask".into(), verify_copy: false, speed_limit_mb: 0, pinned: vec![], tags: HashMap::new(), tabs: vec![], tabs_right: vec![], split: false,
            recent: vec![], recent_files: vec![], sessions: HashMap::new(), remotes: vec![], ui_scale: 1.0, sidebar_w: 210.0, preview_w: 280.0, win: [1280.0, 780.0], group_by: "none".into(), actions: vec![], shortcuts: HashMap::new(), folder_colors: HashMap::new(), use_theme_icons: true, hidden_ui: vec![], show_ext_rtl: false,
            bg_mix: "ri".into(), bg_a: [120, 60, 220], bg_b: [20, 170, 190], bg_fade: false, bg_fade_secs: 8.0, window_opacity: 1.0, panel_opacity: 0.82, glass: false, glass_frost: 0.45, glass_refraction: 0.6,
            pane_layout: "single".into(),
            saved_layouts: HashMap::new(),
            web_bookmarks: vec![
                WebBookmark { title: "Ri on GitHub".into(), url: "https://github.com/OmarHawash-Ri".into(), collection: "Links".into() },
            ],
            folder_emblems: HashMap::new(),
            throw_to_trash: true,
            bg_image: String::new(),
            bg_image_opacity: 0.35,
            sidebar_order: vec!["pinned".into(), "drives".into(), "bookmarks".into(), "network".into(), "cloud".into(), "tags".into(), "trash".into()],
            sidebar_density: "normal".into(),
            welcome_done: false,
            user_name: String::new(),
            user_kind: String::new(),
        }
    }
}

/// The settings as this window last read or wrote them, to tell what it changed since.
static BASE: std::sync::Mutex<Option<Value>> = std::sync::Mutex::new(None);

/// Applies what changed from `base` to `ours` onto `disk`, so that two open windows keep each other's changes.
pub(crate) fn merge(disk: &mut Value, base: &Value, ours: &Value) {
    let (Some(d), Some(b), Some(o)) = (disk.as_object_mut(), base.as_object(), ours.as_object()) else { *disk = ours.clone(); return };
    for k in b.keys() { if !o.contains_key(k) { d.remove(k); } }
    for (k, v) in o {
        match (d.get_mut(k), b.get(k)) {
            (Some(_), Some(was)) if was == v => {}
            (Some(dv), Some(was)) if v.is_object() => merge(dv, was, v),
            _ => { d.insert(k.clone(), v.clone()); }
        }
    }
}

fn path() -> PathBuf { dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("ri-files").join("config.json") }

impl Config {
    /// Whether the light palette is in use, given what the desktop reports.
    pub fn resolve_light(&self, system: Option<eframe::egui::Theme>) -> bool {
        match self.theme.as_str() { "light" => true, "system" => system == Some(eframe::egui::Theme::Light), _ => false }
    }
    pub fn load() -> Config {
        let c = Config::load_from(&path());
        *BASE.lock().unwrap() = serde_json::to_value(&c).ok();
        c
    }
    /// A settings file that cannot be parsed is set aside as `config.json.bad`, not silently replaced.
    pub(crate) fn load_from(p: &std::path::Path) -> Config {
        let Ok(text) = fs::read_to_string(p) else { return Config::default() };
        serde_json::from_str(&text).unwrap_or_else(|_| { let _ = fs::copy(p, p.with_extension("json.bad")); Config::default() })
    }
    pub fn save(&self) {
        // test and screenshot runs must never overwrite the user's real settings
        if std::env::var_os("RI_SELFTEST").is_some() || std::env::var_os("RI_SHOTS").is_some() || std::env::var_os("RI_DEMO").is_some() || std::env::var_os("RI_BENCH").is_some() { return; }
        let p = path();
        if let Some(d) = p.parent() { let _ = fs::create_dir_all(d); }
        let Ok(ours) = serde_json::to_value(self) else { return };
        let mut base = BASE.lock().unwrap();
        let mut out = ours.clone();
        if let (Some(b), Some(mut disk)) = (&*base, fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok())) { merge(&mut disk, b, &ours); out = disk; }
        let Ok(s) = serde_json::to_string_pretty(&out) else { return };
        let tmp = p.with_extension(format!("tmp{}", std::process::id()));
        if fs::write(&tmp, s).is_ok() && fs::rename(&tmp, p).is_ok() { *base = Some(ours); }
    }
}
