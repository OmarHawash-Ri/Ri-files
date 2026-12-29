// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Right-to-left text for Hebrew, Arabic, Persian, Urdu and friends.
//! egui shapes each run of one script with HarfBuzz (so Hebrew letters come out right to left and Arabic is joined), but it does not
//! order runs: a name mixing Hebrew words, spaces, digits and an extension comes out in the wrong order. This module orders the runs
//! with the Unicode bidi algorithm, hands each right-to-left run to egui in reading order, and [`edit`] is a small line editor that
//! keeps the caret and selection logical while the text is drawn visually.
use eframe::egui::{self, pos2, vec2, Align, Color32, FontId, Id, Margin, Rect, Response, Sense, Ui};
use std::{borrow::Cow, ops::Range};
use unicode_bidi::{BidiInfo, Level};

static PENDING: std::sync::Mutex<Vec<char>> = std::sync::Mutex::new(Vec::new());
/// Text typed into a field may use a script no folder name has used yet; the app loads a font for it on its next frame.
fn note_text(s: &str) {
    for c in s.chars().filter(|c| crate::app::needs_glyph_font(*c)) {
        if let Ok(mut p) = PENDING.lock() { if !p.iter().any(|x| (*x as u32) >> 7 == (c as u32) >> 7) && p.len() < 16 { p.push(c); } }
    }
}
pub fn take_pending() -> Vec<char> { PENDING.lock().map(|mut p| std::mem::take(&mut *p)).unwrap_or_default() }

fn text_w(p: &egui::Painter, s: &str, font: &FontId) -> f32 { p.layout_no_wrap(display(s).into_owned(), font.clone(), Color32::WHITE).size().x }

/// Wraps a right-to-left name into at most `rows` lines no wider than `max_w`, **in logical order** (so the first words stay on the first
/// line), cuts the end with "…" when text is left over, then shapes each line. Returns the lines joined by '\n'.
/// egui itself would wrap the already-reordered text, which puts the *end* of the name on the first line and clips the start.
pub fn wrap_rtl(p: &egui::Painter, s: &str, font: &FontId, max_w: f32, rows: usize) -> String {
    let rows = rows.max(1);
    let mut lines: Vec<String> = vec![];
    let (mut cur, mut have, mut truncated) = (String::new(), false, false);
    'words: for w in s.split(' ') {
        let cand = if have { format!("{cur} {w}") } else { w.to_string() };
        if text_w(p, &cand, font) <= max_w { cur = cand; have = true; continue; }
        if have { lines.push(std::mem::take(&mut cur)); have = false; if lines.len() == rows { truncated = true; break 'words; } }
        if text_w(p, w, font) <= max_w { cur = w.to_string(); have = true; continue; }
        // a single word wider than a line: break it by letters
        let mut piece = String::new();
        for ch in w.chars() {
            let c2 = format!("{piece}{ch}");
            if text_w(p, &c2, font) > max_w && !piece.is_empty() {
                lines.push(std::mem::take(&mut piece));
                if lines.len() == rows { truncated = true; break 'words; }
                piece = ch.to_string();
            } else { piece = c2; }
        }
        cur = piece; have = true;
    }
    if !truncated && have { if lines.len() < rows { lines.push(cur); } else { truncated = true; } }
    if truncated {
        if let Some(last) = lines.last_mut() {
            loop {
                let cand = format!("{last}…");
                if text_w(p, &cand, font) <= max_w || last.is_empty() { *last = cand; break; }
                last.pop();
            }
        }
    }
    lines.iter().map(|l| display(l).into_owned()).collect::<Vec<_>>().join("\n")
}

/// One-line version for list rows: right-to-left names that are too wide lose the *end* (shown as "…"), never the start.
pub fn fit_display<'a>(p: &egui::Painter, s: &'a str, font: &FontId, max_w: f32) -> Cow<'a, str> {
    if !has_rtl(s) { return Cow::Borrowed(s); }
    if text_w(p, s, font) <= max_w { return display(s); }
    Cow::Owned(wrap_rtl(p, s, font, max_w, 1))
}

pub fn is_rtl_char(c: char) -> bool { matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF | 0x10800..=0x10FFF | 0x1E800..=0x1EFFF) }
pub fn has_rtl(s: &str) -> bool { s.chars().any(is_rtl_char) }

/// One drawn character: the (possibly shaped) char, the logical characters it stands for, and its bidi level.
#[derive(Clone, Debug, PartialEq)]
pub struct Glyph { pub ch: char, pub src: Range<usize>, pub level: u8 }

/// A shaped line in visual (left to right) order.
#[derive(Clone, Debug, Default)]
pub struct Line { pub glyphs: Vec<Glyph>, pub base_rtl: bool, pub n: usize, char_glyph: Vec<usize> }

fn mirror(c: char) -> char { match c { '(' => ')', ')' => '(', '[' => ']', ']' => '[', '{' => '}', '}' => '{', '<' => '>', '>' => '<', '«' => '»', '»' => '«', c => c } }

/// Which run egui will shape this character in: egui (through HarfBuzz) shapes every run of one script right to left by itself,
/// which reverses its letters and joins Arabic. 0 = not a right-to-left script.
fn rtl_run(c: char) -> u8 {
    match c as u32 { 0x0590..=0x05FF | 0xFB1D..=0xFB4F => 1, 0x0600..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF => 2, 0x10800..=0x10FFF | 0x1E800..=0x1EFFF => 3, _ => 0 }
}

/// Turns the true on-screen order into what egui must be given: egui reverses each right-to-left run itself, so those runs go back
/// to reading order here (and egui's HarfBuzz shaping then joins Arabic letters properly).
fn for_egui(screen: &[char]) -> String {
    let mut out = String::with_capacity(screen.len() * 2);
    let mut i = 0;
    while i < screen.len() {
        let k = rtl_run(screen[i]);
        if k == 0 { out.push(screen[i]); i += 1; continue; }
        let mut j = i;
        while j < screen.len() && rtl_run(screen[j]) == k { j += 1; }
        out.extend(screen[i..j].iter().rev());
        i = j;
    }
    out
}

pub fn layout(s: &str) -> Line {
    let text: String = s.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect();
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    if n == 0 { return Line::default(); }
    // like KDE/Qt: the base direction comes from the first strong letter, so a Hebrew or Arabic name flows from the right
    // (its extension, if shown, ends up at the far left) while a Latin name stays left to right
    let info = BidiInfo::new(&text, None);
    let Some(para) = info.paragraphs.first() else { return Line::default() };
    let levels: Vec<Level> = info.reordered_levels_per_char(para, para.range.clone());
    let order = BidiInfo::reorder_visual(&levels);
    let glyphs: Vec<Glyph> = order.into_iter().map(|k| {
        let level = levels[k].number();
        Glyph { ch: if level % 2 == 1 { mirror(chars[k]) } else { chars[k] }, src: k..k + 1, level }
    }).collect();
    let mut char_glyph = vec![0usize; n];
    for (vi, g) in glyphs.iter().enumerate() { for c in g.src.clone() { char_glyph[c] = vi; } }
    Line { glyphs, base_rtl: para.level.is_rtl(), n, char_glyph }
}

/// What to give egui to draw for `s`: unchanged unless it has right-to-left letters.
pub fn display(s: &str) -> Cow<'_, str> {
    if !has_rtl(s) { return Cow::Borrowed(s); }
    Cow::Owned(layout(s).egui_string())
}

impl Line {
    /// The characters in true on-screen order, left to right.
    pub fn visual_string(&self) -> String { self.glyphs.iter().map(|g| g.ch).collect() }
    /// The same, in the form egui needs (see `for_egui`); egui draws it as `visual_string`.
    pub fn egui_string(&self) -> String { for_egui(&self.glyphs.iter().map(|g| g.ch).collect::<Vec<_>>()) }

    /// Visual boundary (0..=glyphs) where a caret at logical boundary `b` is drawn.
    pub fn caret_vb(&self, b: usize) -> usize {
        if self.glyphs.is_empty() { return 0; }
        if b >= self.n {
            let last = (0..self.glyphs.len()).max_by_key(|&k| self.glyphs[k].src.start).unwrap_or(0);
            return if self.glyphs[last].level % 2 == 0 { last + 1 } else { last };
        }
        let k = self.char_glyph[b];
        if self.glyphs[k].level % 2 == 0 { k } else { k + 1 }
    }

    /// Logical boundaries drawn at visual boundary `vb`.
    pub fn boundaries_at(&self, vb: usize) -> Vec<usize> { (0..=self.n).filter(|&b| self.caret_vb(b) == vb).collect() }

    /// Caret after pressing the left (-1) or right (+1) arrow: one visual step, whatever the direction of the text.
    pub fn step(&self, b: usize, dir: i32) -> usize {
        let vb = self.caret_vb(b) as i64 + dir as i64;
        if vb < 0 || vb as usize > self.glyphs.len() { return b; }
        self.boundaries_at(vb as usize).into_iter().min_by_key(|&c| (c as i64 - b as i64).abs()).unwrap_or(b)
    }
    pub fn visual_end(&self, right: bool) -> usize {
        let vb = if right { self.glyphs.len() } else { 0 };
        self.boundaries_at(vb).into_iter().next().unwrap_or(0)
    }
}

// ------------------------------------------------------------------ the editor

#[derive(Clone, Default)]
struct St { caret: usize, anchor: Option<usize>, scroll: f32, rtl: bool }

pub struct EditOpts<'a> {
    pub width: f32,
    pub hint: &'a str,
    pub font: FontId,
    pub frame: bool,
    pub center: bool,
    pub margin: Margin,
    pub color: Color32,
    pub hint_color: Color32,
    pub accent: Color32,
}

impl<'a> EditOpts<'a> {
    /// Defaults that match egui's own text field in `ui`.
    pub fn new(ui: &Ui, width: f32) -> Self {
        let v = ui.visuals();
        EditOpts { width, hint: "", font: egui::TextStyle::Body.resolve(ui.style()), frame: true, center: false, margin: Margin::symmetric(4, 2), color: v.text_color(), hint_color: v.weak_text_color(), accent: v.selection.stroke.color }
    }
    pub fn hint(mut self, h: &'a str) -> Self { self.hint = h; self }
    pub fn font(mut self, f: FontId) -> Self { self.font = f; self }
    pub fn frame(mut self, f: bool) -> Self { self.frame = f; self }
    pub fn margin(mut self, m: Margin) -> Self { self.margin = m; self }
    pub fn center(mut self, c: bool) -> Self { self.center = c; self }
    pub fn colors(mut self, text: Color32, hint: Color32, accent: Color32) -> Self { self.color = text; self.hint_color = hint; self.accent = accent; self }
}

pub struct EditOut { pub response: Response, pub changed: bool }

/// Shorthand for the common case: a plain field with an optional hint, identified by `salt`.
pub fn field(ui: &mut Ui, salt: &str, text: &mut String, width: f32, hint: &str) -> Response {
    let id = ui.make_persistent_id(salt);
    let o = EditOpts::new(ui, width).hint(hint);
    edit(ui, id, text, &o).response
}

fn st_id(id: Id) -> Id { id.with("rtl-state") }
fn load(ctx: &egui::Context, id: Id) -> Option<St> { ctx.data(|d| d.get_temp::<St>(st_id(id))) }
fn store(ctx: &egui::Context, id: Id, s: St) { ctx.data_mut(|d| d.insert_temp(st_id(id), s)); }

/// Selects characters `a..b` (logical) in the field `id`, whichever of the two editors is active.
pub fn select_range(ctx: &egui::Context, id: Id, a: usize, b: usize) {
    if let Some(mut s) = load(ctx, id).filter(|s| s.rtl) { s.anchor = Some(a); s.caret = b; store(ctx, id, s); return; }
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b))));
    st.store(ctx, id);
}

/// A single-line text field. Behaves like egui's own while the text has no right-to-left letters; once it has some it
/// switches (keeping the caret) to an editor that shapes and reorders the text.
pub fn edit(ui: &mut Ui, id: Id, text: &mut String, o: &EditOpts) -> EditOut {
    if !text.is_ascii() { note_text(text); }
    let was_rtl = load(ui.ctx(), id).map(|s| s.rtl).unwrap_or(false);
    let now_rtl = has_rtl(text);
    if !now_rtl {
        if was_rtl {
            // back to plain text: hand the caret over
            let st = load(ui.ctx(), id).unwrap_or_default();
            let c = st.caret.min(text.chars().count());
            let mut ts = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            ts.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(c))));
            ts.store(ui.ctx(), id);
            store(ui.ctx(), id, St { rtl: false, ..st });
        }
        let mut te = egui::TextEdit::singleline(text).id(id).font(o.font.clone()).desired_width(o.width).margin(o.margin).hint_text(egui::RichText::new(o.hint).color(o.hint_color));
        if !o.frame { te = te.frame(egui::Frame::NONE); }
        if o.center { te = te.horizontal_align(Align::Center); }
        let out = te.show(ui);
        let response = out.response.response;
        return EditOut { changed: response.changed(), response };
    }
    let mut st = load(ui.ctx(), id).filter(|s| s.rtl).unwrap_or_else(|| {
        let c = egui::TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map(|r| r.primary.index.0).unwrap_or_else(|| text.chars().count());
        St { caret: c, anchor: None, scroll: 0.0, rtl: true }
    });
    st.rtl = true;
    let h = (o.font.size * 1.35).ceil() + o.margin.sum().y;
    let size = vec2(if o.width.is_finite() { o.width } else { ui.available_width() }, h);
    let (_, rect) = ui.allocate_space(size);
    let mut resp = ui.interact(rect, id, Sense::click_and_drag());
    let focused = ui.memory(|m| m.has_focus(id));
    if resp.clicked() || resp.drag_started() { ui.memory_mut(|m| m.request_focus(id)); }
    if resp.clicked_elsewhere() && focused { ui.memory_mut(|m| m.surrender_focus(id)); }
    let focused = ui.memory(|m| m.has_focus(id));
    if focused { ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: false, escape: true })); }

    let mut chars: Vec<char> = text.chars().collect();
    let mut line = layout(text);
    let mut changed = false;
    let mut lost = false;
    let sel = |st: &St| st.anchor.filter(|&a| a != st.caret).map(|a| (a.min(st.caret), a.max(st.caret)));

    if focused {
        let events = ui.input(|i| i.events.clone());
        for ev in events {
            let edit_chars = |chars: &mut Vec<char>, st: &mut St, ins: &str, changed: &mut bool| {
                if let Some((a, b)) = sel(st) { chars.drain(a..b); st.caret = a; }
                let new: Vec<char> = ins.chars().filter(|c| !c.is_control()).collect();
                if new.is_empty() { st.anchor = None; return; }
                for (k, c) in new.iter().enumerate() { chars.insert(st.caret + k, *c); }
                st.caret += new.len();
                st.anchor = None;
                *changed = true;
            };
            match ev {
                egui::Event::Text(t) => edit_chars(&mut chars, &mut st, &t, &mut changed),
                egui::Event::Paste(t) => edit_chars(&mut chars, &mut st, &t.replace(['\n', '\r'], " "), &mut changed),
                egui::Event::Ime(egui::ImeEvent::Commit(t)) => edit_chars(&mut chars, &mut st, &t, &mut changed),
                egui::Event::Copy | egui::Event::Cut => {
                    if let Some((a, b)) = sel(&st) {
                        ui.ctx().copy_text(chars[a..b].iter().collect());
                        if matches!(ev, egui::Event::Cut) { chars.drain(a..b); st.caret = a; st.anchor = None; changed = true; }
                    }
                }
                egui::Event::Key { key, pressed: true, modifiers, .. } => {
                    let n = chars.len();
                    let mv = |st: &mut St, to: usize| { if modifiers.shift { if st.anchor.is_none() { st.anchor = Some(st.caret); } } else { st.anchor = None; } st.caret = to; };
                    match key {
                        egui::Key::ArrowLeft | egui::Key::ArrowRight => {
                            let dir = if key == egui::Key::ArrowLeft { -1 } else { 1 };
                            if !modifiers.shift { if let Some((a, b)) = sel(&st) {
                                // collapsing a selection goes to its visual edge
                                let (va, vb) = (line.caret_vb(a), line.caret_vb(b));
                                let pick = if (dir < 0) == (va <= vb) { a } else { b };
                                st.caret = pick; st.anchor = None; continue;
                            } }
                            let to = line.step(st.caret, dir);
                            mv(&mut st, to);
                        }
                        egui::Key::Home => { let to = line.visual_end(false); mv(&mut st, to); }
                        egui::Key::End => { let to = line.visual_end(true); mv(&mut st, to); }
                        egui::Key::A if modifiers.command => { st.anchor = Some(0); st.caret = n; }
                        egui::Key::Backspace => {
                            if let Some((a, b)) = sel(&st) { chars.drain(a..b); st.caret = a; changed = true; }
                            else if st.caret > 0 { st.caret -= 1; chars.remove(st.caret); changed = true; }
                            st.anchor = None;
                        }
                        egui::Key::Delete => {
                            if let Some((a, b)) = sel(&st) { chars.drain(a..b); st.caret = a; changed = true; }
                            else if st.caret < n { chars.remove(st.caret); changed = true; }
                            st.anchor = None;
                        }
                        egui::Key::Enter => { lost = true; }
                        egui::Key::Escape => { lost = true; }
                        _ => {}
                    }
                }
                _ => {}
            }
            // the layout follows every edit so the next event sees the right visual order
            if changed { line = layout(&chars.iter().collect::<String>()); }
            st.caret = st.caret.min(chars.len());
            if let Some(a) = st.anchor { st.anchor = Some(a.min(chars.len())); }
        }
        if changed { *text = chars.iter().collect(); }
        if lost { ui.memory_mut(|m| m.surrender_focus(id)); }
    }

    // ---- paint
    let pad = vec2(o.margin.left as f32, o.margin.top as f32);
    let inner = Rect::from_min_max(rect.min + pad, rect.max - vec2(o.margin.right as f32, o.margin.bottom as f32));
    if o.frame {
        let v = ui.visuals();
        let stroke = if focused { egui::Stroke::new(1.0, o.accent) } else { v.widgets.inactive.bg_stroke };
        ui.painter().rect(rect, 6.0, v.extreme_bg_color, stroke, egui::StrokeKind::Inside);
    }
    let visual = line.egui_string();
    let painter = ui.painter().with_clip_rect(inner.expand2(vec2(0.0, 4.0)));
    if visual.is_empty() {
        if !o.hint.is_empty() {
            let g = painter.layout_no_wrap(o.hint.to_string(), o.font.clone(), o.hint_color);
            painter.galley(pos2(inner.left(), inner.center().y - g.size().y / 2.0), g, o.hint_color);
        }
    }
    let galley = painter.layout_no_wrap(visual.clone(), o.font.clone(), o.color);
    let tw = galley.size().x;
    // where the text starts: right-aligned in right-to-left text, centred when asked
    let base_x = if tw >= inner.width() { inner.left() } else if o.center { inner.center().x - tw / 2.0 } else if line.base_rtl { inner.right() - tw } else { inner.left() };
    let x_of = |vb: usize| -> f32 {
        if vb == 0 { 0.0 } else if vb >= line.glyphs.len() { tw } else { galley.pos_from_cursor(egui::text::CCursor::new(vb)).min.x }
    };
    // keep the caret in view
    let caret_x = x_of(line.caret_vb(st.caret));
    if tw > inner.width() {
        if base_x + st.scroll + caret_x < inner.left() { st.scroll = inner.left() - base_x - caret_x; }
        if base_x + st.scroll + caret_x > inner.right() { st.scroll = inner.right() - base_x - caret_x; }
        st.scroll = st.scroll.clamp(inner.width() - tw, 0.0);
    } else { st.scroll = 0.0; }
    let ox = base_x + st.scroll;
    let ty = inner.center().y - galley.size().y / 2.0;
    if let Some((a, b)) = sel(&st) {
        for c in a..b.min(line.n) {
            let k = line.char_glyph[c];
            let (x0, x1) = (x_of(k), x_of(k + 1));
            painter.rect_filled(Rect::from_min_max(pos2(ox + x0, ty), pos2(ox + x1, ty + galley.size().y)), 0.0, o.accent.gamma_multiply(0.35));
        }
    }
    painter.galley(pos2(ox, ty), galley.clone(), o.color);
    if focused && !lost {
        let x = ox + caret_x;
        painter.line_segment([pos2(x, ty), pos2(x, ty + galley.size().y)], egui::Stroke::new(1.5, o.accent));
    }

    // ---- mouse: click and drag place the caret at the nearest visual boundary
    if resp.is_pointer_button_down_on() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let rel = p.x - ox;
            let vb = (0..=line.glyphs.len()).min_by(|&a, &b| (x_of(a) - rel).abs().partial_cmp(&(x_of(b) - rel).abs()).unwrap_or(std::cmp::Ordering::Equal)).unwrap_or(0);
            let c = line.boundaries_at(vb).into_iter().min_by_key(|&c| (c as i64 - st.caret as i64).abs()).unwrap_or(st.caret);
            if resp.drag_started() || (resp.clicked() && !resp.dragged()) { if !ui.input(|i| i.modifiers.shift) { st.anchor = Some(c); } }
            st.caret = c;
            if resp.clicked() && !resp.dragged() && st.anchor == Some(c) { st.anchor = None; }
        }
    }
    store(ui.ctx(), id, st);
    if changed { resp.mark_changed(); }
    EditOut { response: resp, changed }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vis(s: &str) -> String { layout(s).visual_string() }

    #[test]
    fn latin_text_is_untouched() {
        assert_eq!(display("report 2026.txt"), "report 2026.txt");
        assert!(matches!(display("plain"), Cow::Borrowed(_)));
    }

    #[test]
    fn hebrew_is_reversed_and_keeps_latin_runs() {
        assert_eq!(vis("שלום"), "םולש");
        // Latin and digits inside Hebrew keep their own order
        assert_eq!(vis("שלום abc"), "abc םולש");
        assert_eq!(vis("abc שלום"), "abc םולש");
        assert_eq!(vis("שלום 2026"), "2026 םולש");
        // a name that starts with Hebrew flows from the right: its extension ends up at the far left
        assert_eq!(vis("שלום.txt"), "txt.םולש");
        // a name that starts with Latin stays left to right
        assert_eq!(vis("abc שלום.txt"), "abc םולש.txt");
    }

    #[test]
    fn arabic_is_left_to_egui_to_join_and_words_are_ordered() {
        // on screen the letters of "بيت" run right to left; egui gets the word in reading order and joins it itself
        assert_eq!(vis("بيت"), "تيب");
        assert_eq!(display("بيت"), "بيت");
        // two words: the first word ends up on the right
        assert_eq!(vis("مرحبا بالعالم"), "ملاعلاب ابحرم");
        assert_eq!(display("مرحبا بالعالم"), "بالعالم مرحبا");
        // lam-alef stays two characters; the font makes the ligature
        assert_eq!(layout("لا").glyphs.len(), 2);
    }

    #[test]
    fn egui_gets_each_right_to_left_word_in_reading_order() {
        // egui reverses every Hebrew run itself; reversing them here as well printed every word backwards
        assert_eq!(display("שלום עולם.txt"), "txt.עולם שלום");
        assert_eq!(display("בחינת אמירנט"), "אמירנט בחינת");
        assert_eq!(display("תרגיל 4 חורף"), "חורף 4 תרגיל");
        assert_eq!(display("mixed עברית english"), "mixed עברית english");
        // what egui then draws (each Hebrew run reversed) is the true screen order
        let screen = |s: &str| { let d: Vec<char> = display(s).chars().collect(); for_egui(&d) };
        for s in ["שלום עולם.txt", "בחינת אמירנט", "תרגיל 4 חורף", "(שלום) test", "مرحبا بالعالم.pdf"] { assert_eq!(screen(s), vis(s), "{s}"); }
    }

    #[test]
    fn brackets_mirror_inside_right_to_left_runs() {
        assert_eq!(vis("(שלום)"), "(םולש)");
    }

    #[test]
    fn caret_moves_visually() {
        // pure Hebrew "אבג": logical 0..3, visual order ג ב א. Boundaries sit right to left.
        let l = layout("אבג");
        assert_eq!(l.caret_vb(0), 3);
        assert_eq!(l.caret_vb(3), 0);
        // the left arrow from the logical start goes visually left, i.e. logically forward
        assert_eq!(l.step(0, -1), 1);
        assert_eq!(l.step(1, 1), 0);
        assert_eq!(l.visual_end(false), 3);
        assert_eq!(l.visual_end(true), 0);
        // mixed: "ab" then Hebrew: arrows walk the visual boundaries without jumping
        let m = layout("abאב");
        let mut b = 0; let mut seen = vec![b];
        for _ in 0..6 { let nb = m.step(b, 1); if nb == b { break; } b = nb; seen.push(b); }
        assert_eq!(seen.len(), 5);
    }

    #[test]
    fn empty_and_odd_input() {
        assert_eq!(layout("").glyphs.len(), 0);
        assert_eq!(vis("a\nב"), "a ב");
        let l = layout("\u{64B}"); // a lone mark
        assert_eq!(l.glyphs.len(), 1);
    }
    #[test]
    fn multi_word_hebrew_names_with_extensions() {
        // words run right to left from the right edge; the extension ends at the far left (as KDE shows these names)
        assert_eq!(vis("קובץ שנשלח מהמערכת.pdf"), "pdf.תכרעמהמ חלשנש ץבוק");
        // a bracket pair around Hebrew is mirrored
        assert_eq!(vis("אבג(דהו).pdf"), "pdf.(והד)גבא");
        // trailing spaces are kept (they are part of the name)
        assert_eq!(vis("אב   ").chars().filter(|c| *c == ' ').count(), 3);
    }

    /// Runs one frame of the editor with the given input events and returns whether it still has focus.
    fn frame(ctx: &egui::Context, id: Id, text: &mut String, events: Vec<egui::Event>, focus: bool) -> bool {
        let raw = egui::RawInput { events, focused: true, screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))), ..Default::default() };
        let mut focused = false;
        let mut out = ctx.run_ui(raw, |ui| {
            let o = EditOpts::new(ui, 200.0);
            if focus { ui.memory_mut(|m| m.request_focus(id)); }
            let _ = edit(ui, id, text, &o);
            focused = ui.memory(|m| m.has_focus(id));
        });
        out.textures_delta.clear();
        focused
    }
    fn key(k: egui::Key) -> egui::Event { egui::Event::Key { key: k, physical_key: Some(k), pressed: true, repeat: false, modifiers: egui::Modifiers::NONE } }

    #[test]
    fn typing_and_deleting_hebrew_stays_logical() {
        let ctx = egui::Context::default();
        let id = Id::new("t1");
        let mut text = String::new();
        frame(&ctx, id, &mut text, vec![], true);
        // typing "שלום" one letter at a time, as a keyboard would
        for ch in ["ש", "ל", "ו", "ם"] { frame(&ctx, id, &mut text, vec![egui::Event::Text(ch.into())], false); }
        assert_eq!(text, "שלום");
        frame(&ctx, id, &mut text, vec![key(egui::Key::Backspace)], false);
        assert_eq!(text, "שלו");
        // the left arrow moves visually left, which in Hebrew is logically forward; typing then inserts at the caret
        frame(&ctx, id, &mut text, vec![key(egui::Key::Home)], false);   // visual start = logical end
        frame(&ctx, id, &mut text, vec![egui::Event::Text("x".into())], false);
        assert_eq!(text, "שלוx");
        frame(&ctx, id, &mut text, vec![key(egui::Key::ArrowRight), key(egui::Key::ArrowRight)], false);
        frame(&ctx, id, &mut text, vec![egui::Event::Text("y".into())], false);
        assert_eq!(text.chars().count(), 5);
        assert!(text.contains('y'));
    }

    #[test]
    fn arabic_word_is_edited_by_letters_not_by_shaped_forms() {
        let ctx = egui::Context::default();
        let id = Id::new("t2");
        let mut text = "بيت".to_string();
        frame(&ctx, id, &mut text, vec![], true);
        frame(&ctx, id, &mut text, vec![key(egui::Key::End)], false);
        frame(&ctx, id, &mut text, vec![key(egui::Key::Backspace)], false);
        // End is the visual right edge = logical start in right-to-left text, so nothing is before it to delete
        assert_eq!(text, "بيت");
        frame(&ctx, id, &mut text, vec![key(egui::Key::Home), key(egui::Key::Backspace)], false);
        assert_eq!(text, "بي");
    }

    #[test]
    fn enter_and_escape_give_up_focus_and_plain_text_still_edits() {
        let ctx = egui::Context::default();
        let id = Id::new("t3");
        let mut text = "שלום".to_string();
        assert!(frame(&ctx, id, &mut text, vec![], true));
        assert!(!frame(&ctx, id, &mut text, vec![key(egui::Key::Enter)], false));
        let id2 = Id::new("t4");
        let mut plain = "abc".to_string();
        frame(&ctx, id2, &mut plain, vec![], true);
        frame(&ctx, id2, &mut plain, vec![egui::Event::Text("d".into())], false);
        assert!(plain.starts_with("abc") && plain.contains('d'));
        // typing Hebrew into a plain field switches editors without losing text or focus
        let mut mixed = "abc".to_string();
        let id3 = Id::new("t5");
        frame(&ctx, id3, &mut mixed, vec![], true);
        frame(&ctx, id3, &mut mixed, vec![egui::Event::Text("ש".into())], false);
        assert!(has_rtl(&mixed) && mixed.starts_with("abc"));
        let still = frame(&ctx, id3, &mut mixed, vec![egui::Event::Text("ל".into())], false);
        assert!(still && mixed.chars().filter(|c| is_rtl_char(*c)).count() == 2, "{mixed}");
    }
}
