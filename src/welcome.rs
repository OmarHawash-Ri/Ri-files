// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! The first-run welcome: hello in the system's language, your name, a suggested theme, then a five-stop tour.
use crate::{app::App, config::Config, theme::{self, Semi}};
use eframe::egui::{self, pos2, vec2, Align2, Color32, Context, FontId, Id, Rect, RichText, Sense, Ui};

const GITHUB: &str = "https://github.com/OmarHawash-Ri";
const INSTAGRAM: &str = "https://www.instagram.com/ri.projects";

/// Language code, its name in English, "hello", "hi".
const GREETINGS: &[(&str, &str, &str, &str)] = &[
    ("en", "English", "Hello", "Hi"), ("he", "Hebrew", "שלום", "היי"), ("ar", "Arabic", "مرحبا", "أهلا"), ("es", "Spanish", "Hola", "¡Buenas!"),
    ("fr", "French", "Bonjour", "Salut"), ("de", "German", "Hallo", "Hi"), ("it", "Italian", "Ciao", "Salve"), ("pt", "Portuguese", "Olá", "Oi"),
    ("ru", "Russian", "Здравствуйте", "Привет"), ("uk", "Ukrainian", "Вітаю", "Привіт"), ("tr", "Turkish", "Merhaba", "Selam"), ("nl", "Dutch", "Hallo", "Hoi"),
    ("pl", "Polish", "Dzień dobry", "Cześć"), ("sv", "Swedish", "Hej", "Tjena"), ("nb", "Norwegian", "Hallo", "Hei"), ("da", "Danish", "Hallo", "Hej"),
    ("fi", "Finnish", "Hei", "Moi"), ("el", "Greek", "Γεια σου", "Γεια"), ("cs", "Czech", "Dobrý den", "Ahoj"), ("ro", "Romanian", "Bună", "Salut"),
    ("hu", "Hungarian", "Üdvözlöm", "Szia"), ("hi", "Hindi", "नमस्ते", "हाय"), ("th", "Thai", "สวัสดี", "หวัดดี"), ("vi", "Vietnamese", "Xin chào", "Chào"),
    ("id", "Indonesian", "Halo", "Hai"), ("fa", "Persian", "درود", "سلام"), ("ur", "Urdu", "السلام علیکم", "سلام"),
    ("ja", "Japanese", "こんにちは", "やあ"), ("ko", "Korean", "안녕하세요", "안녕"), ("zh", "Chinese", "你好", "嗨"),
];

/// The greetings that flash past before settling on the user's own.
const PARADE: &[&str] = &["Hello", "Hola", "Bonjour", "こんにちは", "مرحبا", "שלום"];
const PARADE_STEP: f64 = 0.32;

/// "he_IL.UTF-8", "he-IL" and "iw_IL" all give "he"; anything unknown gives "en".
fn language_of(locale: &str) -> &'static str {
    let code = locale.split(['_', '-', '.', '@', ':']).next().unwrap_or("").to_ascii_lowercase();
    let code = match code.as_str() { "iw" => "he", "no" | "nn" => "nb", "in" => "id", c => c };
    GREETINGS.iter().find(|g| g.0 == code).map_or("en", |g| g.0)
}

#[cfg(windows)]
fn system_locale() -> String {
    let mut buf = [0u16; 85];
    let n = unsafe { windows_sys::Win32::Globalization::GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..(n.max(1) - 1) as usize])
}

#[cfg(not(windows))]
fn system_locale() -> String {
    #[cfg(target_os = "macos")]
    if let Ok(o) = std::process::Command::new("defaults").args(["read", "-g", "AppleLocale"]).output() {
        if o.status.success() { return String::from_utf8_lossy(&o.stdout).trim().to_string(); }
    }
    ["LANGUAGE", "LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| !v.is_empty() && v != "C" && v != "POSIX").unwrap_or_default()
}

/// Who is using it, and the theme suggested to them (an index into `LOOKS`).
const KINDS: &[(&str, &str, usize)] = &[
    ("gamer", "Gamer", 1), ("developer", "Developer", 2), ("creator", "Creator", 3),
    ("student", "Student", 4), ("work", "Work", 5), ("everyday", "Just me", 0),
];

/// Name, theme, background mix, accent, liquid glass.
struct Look { name: &'static str, theme: &'static str, mix: &'static str, accent: [u8; 3], glass: bool }
const LOOKS: &[Look] = &[
    Look { name: "Ri glow", theme: "dark", mix: "ri", accent: [255, 106, 26], glass: false },
    Look { name: "Arcade", theme: "dark", mix: "grape", accent: [176, 96, 255], glass: true },
    Look { name: "Terminal", theme: "gray", mix: "graphite", accent: [60, 190, 120], glass: false },
    Look { name: "Studio", theme: "dark", mix: "aurora", accent: [30, 190, 165], glass: true },
    Look { name: "Daylight", theme: "light", mix: "ocean", accent: [36, 120, 224], glass: false },
    Look { name: "Paper", theme: "light", mix: "graphite", accent: [196, 92, 40], glass: false },
];

/// The five things the tour points at, in order; `chrome` reports where each one is with [`mark`].
const TOUR: [(&str, &str); 5] = [
    ("Your places", "Home, your drives, pinned folders, tags and the Trash. Click one to go there."),
    ("Where you are", "Click any part of the path to jump back to it, or click the empty space to type a path."),
    ("Your files", "Double-click to open. Space takes a quick look. Right-click for everything else."),
    ("Actions", "New, cut, copy, paste, rename and trash for whatever you selected."),
    ("Search or run anything", "Press Ctrl+K to find a file or any command without hunting for it."),
];
pub const PLACES: usize = 0;
pub const PATH: usize = 1;
pub const FILES: usize = 2;
pub const ACTIONS: usize = 3;
pub const SEARCH: usize = 4;

fn mark_id(i: usize) -> Id { Id::new(("welcome-tour", i)) }
pub fn mark(ctx: &Context, i: usize, r: Rect) { ctx.data_mut(|d| d.insert_temp(mark_id(i), r)); }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step { Hello, You, Theme, Begin, Tour(usize) }

#[derive(Clone)]
struct Before { theme: String, mix: String, accent: [u8; 3], glass: bool }

pub struct Welcome {
    step: Step,
    /// When the current screen appeared (set on its first frame).
    since: Option<f64>,
    name: String,
    kind: Option<usize>,
    look: Option<usize>,
    first_run: bool,
    /// The look to go back to if the welcome is skipped before the theme is accepted.
    before: Before,
    accepted: bool,
    lang: &'static str,
    fonts_asked: bool,
}

impl Welcome {
    pub fn new(cfg: &Config) -> Welcome {
        Welcome {
            step: Step::Hello, since: None, name: cfg.user_name.clone(),
            kind: KINDS.iter().position(|k| k.0 == cfg.user_kind), look: None, first_run: !cfg.welcome_done,
            before: Before { theme: cfg.theme.clone(), mix: cfg.bg_mix.clone(), accent: cfg.accent, glass: cfg.glass },
            accepted: false, lang: language_of(&system_locale()), fonts_asked: false,
        }
    }
    pub fn step(&self) -> Step { self.step }
    /// Screenshot harness: jump to a screen with its entrance already finished.
    pub fn show_step(&mut self, step: Step) { self.step = step; self.since = Some(-100.0); }
    fn go(&mut self, step: Step) { self.step = step; self.since = None; }
    fn suggested(&self) -> usize { self.kind.map_or(0, |k| KINDS[k].2) }
}

fn apply_look(cfg: &mut Config, l: &Look) { cfg.theme = l.theme.into(); cfg.bg_mix = l.mix.into(); cfg.accent = l.accent; cfg.glass = l.glass; }

fn open_link(app: &mut App, url: &str) {
    if let Err(e) = crate::apps::open_default(std::path::Path::new(url)) { app.toast(&e, true); }
}

fn finish(app: &mut App, w: &Welcome) {
    if !w.accepted {
        let b = w.before.clone();
        app.cfg.theme = b.theme; app.cfg.bg_mix = b.mix; app.cfg.accent = b.accent; app.cfg.glass = b.glass;
        app.theme_dirty = true;
    }
    app.cfg.user_name = w.name.trim().to_string();
    app.cfg.user_kind = w.kind.map_or(String::new(), |k| KINDS[k].0.to_string());
    app.cfg.welcome_done = true;
    app.save_cfg();
}

/// Draws the welcome over the whole window. Call after the normal layout.
pub fn show(app: &mut App, ctx: &Context) {
    let Some(mut w) = app.welcome.take() else { return };
    if !w.fonts_asked {
        w.fonts_asked = true;
        let own = GREETINGS.iter().find(|g| g.0 == w.lang).map_or("", |g| g.2);
        app.load_font_buckets(PARADE.iter().flat_map(|s| s.chars()).chain(own.chars()).filter(|c| crate::app::needs_glyph_font(*c)).collect());
    }
    let now = ctx.input(|i| i.time);
    let age = now - *w.since.get_or_insert(now);
    let screen = ctx.content_rect();
    let mut done = false;
    egui::Area::new(Id::new("welcome")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
        ui.set_clip_rect(screen);
        ui.allocate_rect(screen, Sense::click_and_drag()); // nothing underneath can be clicked
        done = if let Step::Tour(i) = w.step { tour(app, ui, &mut w, i, screen, age) } else { pages(app, ui, &mut w, screen, age) };
    });
    if done { finish(app, &w); } else { app.welcome = Some(w); }
}

fn ease(age: f64, delay: f64) -> f32 { let t = ((age - delay) / 0.45).clamp(0.0, 1.0) as f32; 1.0 - (1.0 - t).powi(3) }

/// The full-window screens before the tour.
fn pages(app: &mut App, ui: &mut Ui, w: &mut Welcome, screen: Rect, age: f64) -> bool {
    let ctx = ui.ctx().clone();
    let pal = app.pal;
    let radius = if ctx.input(|i| i.viewport().maximized.unwrap_or(false) || i.viewport().fullscreen.unwrap_or(false)) { 0.0 } else { theme::WINDOW_R as f32 };
    if let Some((grid, lead)) = app.bg {
        theme::background(ui.painter(), screen, radius, &grid, 1.0);
        theme::orbs(ui.painter(), screen, lead, pal.light, 0.8);
    }

    // the title bar is covered, so keep a way to move and close the window
    let bar = Rect::from_min_size(screen.min, vec2(screen.width() - 46.0, theme::TITLEBAR_H));
    if ui.interact(bar, Id::new("welcome-drag"), Sense::drag()).drag_started() { ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag); }
    let x = Rect::from_min_size(pos2(screen.right() - 46.0, screen.top()), vec2(46.0, theme::TITLEBAR_H));
    let xr = ui.interact(x, Id::new("welcome-close"), Sense::click());
    if xr.hovered() { ui.painter().rect_filled(x, egui::CornerRadius { nw: 0, ne: radius as u8, sw: 0, se: 0 }, Color32::from_rgb(196, 43, 28)); }
    let st = egui::Stroke::new(1.2, if xr.hovered() { Color32::WHITE } else { pal.text });
    let c = x.center();
    ui.painter().line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], st);
    ui.painter().line_segment([c + vec2(5.0, -5.0), c + vec2(-5.0, 5.0)], st);
    if xr.clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }

    let body = Rect::from_min_max(pos2(screen.left() + 20.0, screen.top() + theme::TITLEBAR_H), pos2(screen.right() - 20.0, screen.bottom() - 52.0));
    let col = Rect::from_center_size(body.center(), vec2(body.width().min(560.0), body.height()));
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(col).layout(egui::Layout::top_down(egui::Align::Center)));
    c.set_opacity(ease(age, 0.0));
    // centre the page vertically using the height it had last frame, and slide it up as it appears
    let hid = Id::new(("welcome-h", w.step.as_key()));
    let last_h: f32 = ctx.data(|d| d.get_temp(hid)).unwrap_or(360.0);
    c.add_space(((col.height() - last_h) / 2.0).max(0.0) + (1.0 - ease(age, 0.0)) * 22.0);
    let top = c.cursor().top();
    let mut skip = false;
    match w.step {
        Step::Hello => hello(&mut c, w, &pal, age),
        Step::You => you(app, &mut c, w, &pal),
        Step::Theme => look(app, &mut c, w, &pal, screen.height() < 520.0),
        Step::Begin => begin(app, &mut c, w, &pal),
        Step::Tour(_) => {}
    }
    let h = c.cursor().top() - top;
    if (h - last_h).abs() > 0.5 { ctx.data_mut(|d| d.insert_temp(hid, h)); ctx.request_repaint(); }
    if age < 1.6 || (w.step == Step::Hello && age < PARADE.len() as f64 * PARADE_STEP + 1.6) { ctx.request_repaint(); }

    // progress dots and Skip
    let at = match w.step { Step::Hello => 0, Step::You => 1, Step::Theme => 2, _ => 3 };
    for i in 0..4 {
        let p = pos2(screen.center().x + (i as f32 - 1.5) * 16.0, screen.bottom() - 28.0);
        ui.painter().circle_filled(p, if i == at { 4.0 } else { 3.0 }, if i == at { pal.accent } else { pal.faint.gamma_multiply(0.6) });
    }
    let sr = Rect::from_min_size(pos2(screen.right() - 92.0, screen.bottom() - 44.0), vec2(72.0, 30.0));
    if ui.put(sr, egui::Button::new(RichText::new("Skip").color(pal.muted)).frame(false)).clicked() { skip = true; }
    skip
}

impl Step { fn as_key(self) -> u8 { match self { Step::Hello => 0, Step::You => 1, Step::Theme => 2, Step::Begin => 3, Step::Tour(i) => 4 + i as u8 } } }

fn primary(ui: &mut Ui, text: &str, accent: Color32) -> bool {
    let b = egui::Button::new(RichText::new(text).size(15.0).semi().color(theme::on(accent))).fill(accent).min_size(vec2(170.0, 38.0)).corner_radius(19.0);
    ui.add(b).clicked()
}

fn chip(ui: &mut Ui, r: Rect, text: &str, on: bool, pal: &theme::Pal) -> bool {
    let resp = ui.interact(r, Id::new(("welcome-chip", text)), Sense::click());
    ui.painter().rect_filled(r, theme::RADIUS, if on { pal.accent } else if resp.hovered() { pal.press } else { pal.surface });
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, FontId::proportional(14.0), if on { theme::on(pal.accent) } else { pal.text });
    resp.clicked()
}

fn hello(ui: &mut Ui, w: &mut Welcome, pal: &theme::Pal, age: f64) {
    let own = GREETINGS.iter().find(|g| g.0 == w.lang).unwrap_or(&GREETINGS[0]);
    // without a font for a script (no fontconfig on Windows) fall back to English rather than show boxes
    let readable = |ui: &Ui, s: &str| ui.ctx().fonts_mut(|f| f.has_glyphs(&FontId::proportional(20.0), s));
    let own = if readable(ui, own.2) && readable(ui, own.3) { own } else { &GREETINGS[0] };
    let i = (age / PARADE_STEP) as usize;
    let settled = i >= PARADE.len();
    let word = if settled { own.2 } else { PARADE[i] };
    let word = if readable(ui, word) { word } else { "Hello" };
    let pop = if settled { ease(age, PARADE.len() as f64 * PARADE_STEP) } else { 1.0 };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 100.0), Sense::hover());
    ui.painter().text(r.center(), Align2::CENTER_CENTER, crate::rtl::display(word), FontId::proportional(52.0 + 16.0 * pop), if settled { pal.accent } else { pal.muted });
    ui.add_space(10.0);
    let after = PARADE.len() as f64 * PARADE_STEP + 0.25;
    ui.scope(|ui| {
        ui.multiply_opacity(ease(age, after));
        ui.label(RichText::new("Welcome to Ri Files").size(26.0).semi());
        ui.add_space(4.0);
        ui.label(RichText::new(format!("{}! Your computer speaks {}.", crate::rtl::display(own.3), own.1)).size(14.0).color(pal.muted));
        ui.add_space(22.0);
        if primary(ui, "Nice to meet you", pal.accent) || ui.input(|i| i.key_pressed(egui::Key::Enter)) { w.go(Step::You); }
    });
}

fn you(app: &mut App, ui: &mut Ui, w: &mut Welcome, pal: &theme::Pal) {
    ui.label(RichText::new("What should I call you?").size(24.0).semi());
    ui.add_space(12.0);
    let id = Id::new("welcome-name");
    let o = crate::rtl::EditOpts::new(ui, 260.0).hint("Your name").font(FontId::proportional(18.0)).margin(egui::Margin::symmetric(12, 8)).center(true);
    let r = crate::rtl::edit(ui, id, &mut w.name, &o).response;
    if ui.ctx().memory(|m| m.focused().is_none()) { r.request_focus(); }
    ui.add_space(22.0);
    ui.label(RichText::new("And what kind of person are you?").size(16.0));
    ui.add_space(10.0);
    let (grid, _) = ui.allocate_exact_size(vec2(408.0, 80.0), Sense::hover());
    for (i, k) in KINDS.iter().enumerate() {
        let r = Rect::from_min_size(grid.min + vec2((i % 3) as f32 * 138.0, (i / 3) as f32 * 44.0), vec2(132.0, 36.0));
        if chip(ui, r, k.1, w.kind == Some(i), pal) { w.kind = Some(i); }
    }
    ui.add_space(24.0);
    if primary(ui, "Continue", pal.accent) || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        if w.first_run { let s = w.suggested(); w.look = Some(s); apply_look(&mut app.cfg, &LOOKS[s]); app.theme_dirty = true; }
        w.go(Step::Theme);
    }
}

fn look(app: &mut App, ui: &mut Ui, w: &mut Welcome, pal: &theme::Pal, short: bool) {
    let suggested = w.suggested();
    ui.label(RichText::new("Pick your look").size(24.0).semi());
    let why = match w.kind { Some(k) if k != KINDS.len() - 1 => format!("For a {} I suggest {}.", KINDS[k].1.to_lowercase(), LOOKS[suggested].name), _ => format!("I suggest {}.", LOOKS[suggested].name) };
    let why = if w.kind.is_some_and(|k| KINDS[k].0 == "work") { format!("For work I suggest {}.", LOOKS[suggested].name) } else { why };
    ui.label(RichText::new(why).color(pal.muted));
    ui.add_space(if short { 8.0 } else { 14.0 });
    // the little pictures shrink in a short window so the button stays clear of the dots
    let ph = if short { 52.0 } else { 76.0 };
    let k = ph / 76.0;
    let cw = ((ui.available_width() - 20.0) / 3.0).min(168.0);
    let (grid, _) = ui.allocate_exact_size(vec2(cw * 3.0 + 20.0, (ph + 36.0) * 2.0 - 10.0), Sense::hover());
    for (i, l) in LOOKS.iter().enumerate() {
        let r = Rect::from_min_size(grid.min + vec2((i % 3) as f32 * (cw + 10.0), (i / 3) as f32 * (ph + 36.0)), vec2(cw, ph + 26.0));
        let resp = ui.interact(r, Id::new(("welcome-look", i)), Sense::click());
        let p = ui.painter();
        // a tiny picture of the window in that look
        let light = l.theme == "light";
        let preview = Config { bg_mix: l.mix.into(), ..Config::default() };
        let pic = Rect::from_min_size(r.min, vec2(r.width(), ph));
        theme::background(p, pic, 10.0, &theme::grid(&preview, light, 0.0), 1.0);
        let ink = if light { Color32::from_black_alpha(60) } else { Color32::from_white_alpha(60) };
        for row in 0..3 { p.rect_filled(Rect::from_min_size(pic.min + vec2(10.0, (14.0 + row as f32 * 11.0) * k), vec2(22.0, 5.0 * k)), 2.0, ink); }
        let card = Rect::from_min_max(pic.min + vec2(40.0, 8.0), pic.max - vec2(8.0, 8.0));
        p.rect_filled(card, 6.0, if light { Color32::from_white_alpha(200) } else { Color32::from_black_alpha(120) });
        for row in 0..4 { p.rect_filled(Rect::from_min_size(card.min + vec2(8.0, (9.0 + row as f32 * 13.0) * k), vec2(card.width() * [0.7, 0.5, 0.62, 0.42][row], 6.0 * k)), 3.0, if row == 1 { Color32::from_rgb(l.accent[0], l.accent[1], l.accent[2]) } else { ink }); }
        let on = w.look == Some(i);
        if on || resp.hovered() { p.rect_stroke(pic, 10.0, egui::Stroke::new(if on { 2.5 } else { 1.0 }, if on { pal.accent } else { pal.muted }), egui::StrokeKind::Outside); }
        let name = if i == suggested { format!("{} · suggested", l.name) } else { l.name.to_string() };
        p.text(pos2(r.center().x, pic.bottom() + 14.0), Align2::CENTER_CENTER, name, FontId::proportional(12.5), if on { pal.text } else { pal.muted });
        if resp.clicked() { w.look = Some(i); apply_look(&mut app.cfg, l); app.theme_dirty = true; }
    }
    ui.add_space(if short { 8.0 } else { 16.0 });
    let label = if w.look.is_some() { "Use this look" } else { "Keep mine" };
    if primary(ui, label, pal.accent) || ui.input(|i| i.key_pressed(egui::Key::Enter)) { w.accepted = true; w.go(Step::Begin); }
}

fn begin(app: &mut App, ui: &mut Ui, w: &mut Welcome, pal: &theme::Pal) {
    let name = w.name.trim();
    let title = if name.is_empty() { "You're all set".to_string() } else { format!("You're all set, {name}") };
    ui.label(RichText::new(crate::rtl::display(&title)).size(26.0).semi());
    ui.add_space(6.0);
    ui.label(RichText::new("Ri Files is made by Ri (Omar). Come say hi:").color(pal.muted));
    ui.add_space(14.0);
    let (row, _) = ui.allocate_exact_size(vec2(410.0, 36.0), Sense::hover());
    let gh = Rect::from_min_size(row.min, vec2(200.0, 36.0));
    let ig = Rect::from_min_size(row.min + vec2(210.0, 0.0), vec2(200.0, 36.0));
    if chip(ui, gh, "GitHub · OmarHawash-Ri", false, pal) { open_link(app, GITHUB); }
    if chip(ui, ig, "Instagram · @ri.projects", false, pal) { open_link(app, INSTAGRAM); }
    ui.add_space(28.0);
    if primary(ui, "Let's begin", pal.accent) || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
        app.show_sidebar = true;
        w.go(Step::Tour(0));
    }
}

/// Dims the app, leaves one thing lit and explains it.
fn tour(app: &mut App, ui: &mut Ui, w: &mut Welcome, i: usize, screen: Rect, age: f64) -> bool {
    let ctx = ui.ctx().clone();
    let pal = app.pal;
    let target: Rect = ctx.data(|d| d.get_temp(mark_id(i))).unwrap_or(Rect::from_center_size(screen.center(), vec2(200.0, 60.0)));
    let t = target.expand(4.0).intersect(screen.shrink(2.0));
    let shade = Color32::from_black_alpha(165);
    let p = ui.painter();
    p.rect_filled(Rect::from_min_max(screen.min, pos2(screen.right(), t.top())), 0.0, shade);
    p.rect_filled(Rect::from_min_max(pos2(screen.left(), t.bottom()), screen.max), 0.0, shade);
    p.rect_filled(Rect::from_min_max(pos2(screen.left(), t.top()), pos2(t.left(), t.bottom())), 0.0, shade);
    p.rect_filled(Rect::from_min_max(pos2(t.right(), t.top()), pos2(screen.right(), t.bottom())), 0.0, shade);
    let pulse = (ctx.input(|i| i.time) * 3.0).sin() as f32 * 0.5 + 0.5;
    p.rect_stroke(t, 9.0, egui::Stroke::new(2.0 + pulse, pal.accent), egui::StrokeKind::Outside);
    ctx.request_repaint_after(std::time::Duration::from_millis(50));

    // beside the target if there is room, else under or over it, else inside it
    let size = vec2(300.0, 140.0);
    let pos = if t.right() + size.x + 24.0 < screen.right() && t.width() < screen.width() / 2.0 { pos2(t.right() + 14.0, t.top() + 6.0) }
        else if t.bottom() + size.y + 24.0 < screen.bottom() { pos2(t.center().x - size.x / 2.0, t.bottom() + 14.0) }
        else if t.top() - size.y - 24.0 > screen.top() { pos2(t.center().x - size.x / 2.0, t.top() - size.y - 14.0) }
        else { pos2(t.center().x - size.x / 2.0, t.bottom() - size.y - 24.0) };
    let pos = pos2(pos.x.clamp(screen.left() + 10.0, screen.right() - size.x - 10.0), pos.y.clamp(screen.top() + 10.0, screen.bottom() - size.y - 10.0) + (1.0 - ease(age, 0.0)) * 10.0);
    if age < 0.5 { ctx.request_repaint(); }
    let card = Rect::from_min_size(pos, size);
    ui.painter().rect_filled(card, 12.0, pal.card);
    let mut c = ui.new_child(egui::UiBuilder::new().max_rect(card.shrink(14.0)).layout(egui::Layout::top_down(egui::Align::Min)));
    c.set_opacity(ease(age, 0.0));
    c.label(RichText::new(TOUR[i].0).size(16.0).semi().color(pal.accent));
    c.add_space(2.0);
    c.label(RichText::new(TOUR[i].1).size(13.0));
    let row = Rect::from_min_max(pos2(card.left() + 14.0, card.bottom() - 42.0), pos2(card.right() - 14.0, card.bottom() - 12.0));
    let mut b = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)));
    let last = i + 1 == TOUR.len();
    let next = egui::Button::new(RichText::new(if last { "Done" } else { "Next" }).semi().color(theme::on(pal.accent))).fill(pal.accent).min_size(vec2(72.0, 28.0));
    let next = b.add(next).clicked() || b.input(|i| i.key_pressed(egui::Key::Enter));
    let skip = !last && b.button(RichText::new("Skip").color(pal.muted)).clicked();
    b.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.label(RichText::new(format!("{} of {}", i + 1, TOUR.len())).color(pal.faint)));
    if next && !last { w.go(Step::Tour(i + 1)); }
    skip || (next && last)
}

#[cfg(test)]
mod tests {
    #[test]
    fn locales_give_their_language() {
        for (l, want) in [("he_IL.UTF-8", "he"), ("iw_IL", "he"), ("ar-EG", "ar"), ("en_US:en", "en"), ("no_NO", "nb"), ("", "en"), ("xx_YY", "en")] {
            assert_eq!(super::language_of(l), want, "{l}");
        }
    }

    #[test]
    fn only_a_fresh_install_sees_the_welcome() {
        let d = std::env::temp_dir().join(format!("ri-welcome-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("config.json");
        assert!(!crate::config::Config::load_from(&p).welcome_done, "no settings file yet");
        std::fs::write(&p, "{\"theme\":\"light\"}").unwrap();
        assert!(crate::config::Config::load_from(&p).welcome_done, "settings from an older version");
        std::fs::write(&p, "{\"welcome_done\":false}").unwrap();
        assert!(!crate::config::Config::load_from(&p).welcome_done, "closed before finishing");
        let _ = std::fs::remove_dir_all(&d);
    }
}
