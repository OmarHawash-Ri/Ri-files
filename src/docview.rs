// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! A native look at Office documents without an Office suite: Word / Writer files as white pages, PowerPoint / Impress
//! files as slide cards and Excel / Calc files as a grid. Read straight from the zip, drawn with egui.
use crate::theme::Pal;
use eframe::egui::{self, pos2, vec2, Color32, FontFamily, FontId, Rect, Sense, Stroke, Ui};
use regex::Regex;
use std::{io::Read, path::Path};

#[derive(Clone, Debug, PartialEq)]
pub struct Block { pub text: String, /// 0 body, 1 title, 2 heading
    pub level: u8 }
#[derive(Clone, Debug, PartialEq)]
pub struct Slide { pub title: String, pub body: Vec<String> }
#[derive(Clone, Debug, PartialEq)]
pub enum Doc { Pages(Vec<Block>), Slides(Vec<Slide>), Sheet(Vec<Vec<String>>) }

pub fn supports(ext: &str) -> bool { matches!(ext, "docx" | "pptx" | "xlsx" | "odt" | "odp" | "ods") }

const MAX_BLOCKS: usize = 400;
const MAX_SLIDES: usize = 30;
const MAX_ROWS: usize = 60;
const MAX_COLS: usize = 14;

fn read_part(z: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let mut s = String::new();
    z.by_name(name).ok()?.take(12_000_000).read_to_string(&mut s).ok()?;
    Some(s)
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&#10;", "\n").replace("&amp;", "&")
}

fn tags() -> &'static Regex { static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new(); R.get_or_init(|| Regex::new(r"<[^>]+>").unwrap()) }
fn text_of(xml: &str) -> String { unescape(&tags().replace_all(&xml.replace("<w:tab/>", "\t").replace("<w:br/>", "\n").replace("<text:tab/>", "\t").replace("<text:line-break/>", "\n"), "")) }

pub fn load(path: &Path, ext: &str) -> Option<Doc> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
    let doc = match ext {
        "docx" => docx(&read_part(&mut z, "word/document.xml")?),
        "odt" => odf_pages(&read_part(&mut z, "content.xml")?),
        "pptx" => pptx(&mut z),
        "odp" => odp(&read_part(&mut z, "content.xml")?),
        "xlsx" => xlsx(&mut z)?,
        "ods" => ods(&read_part(&mut z, "content.xml")?),
        _ => return None,
    };
    let empty = match &doc { Doc::Pages(b) => b.is_empty(), Doc::Slides(s) => s.is_empty(), Doc::Sheet(r) => r.is_empty() };
    if empty { None } else { Some(doc) }
}

fn docx(xml: &str) -> Doc {
    let (p_re, style_re, t_re) = (Regex::new(r"(?s)<w:p\b[^>]*>(.*?)</w:p>").unwrap(), Regex::new(r#"<w:pStyle w:val="([^"]+)""#).unwrap(), Regex::new(r"(?s)<w:t(?: [^>]*)?>(.*?)</w:t>").unwrap());
    let mut out = vec![];
    for c in p_re.captures_iter(xml) {
        let body = &c[1];
        let mut text = String::new();
        for t in t_re.captures_iter(body) { text.push_str(&unescape(&t[1])); }
        if body.contains("<w:tab/>") && text.is_empty() { continue; }
        let level = match style_re.captures(body).map(|s| s[1].to_lowercase()) {
            Some(s) if s == "title" => 1,
            Some(s) if s.starts_with("heading") || s == "subtitle" => 2,
            _ => 0,
        };
        if text.trim().is_empty() { continue; }
        out.push(Block { text, level });
        if out.len() >= MAX_BLOCKS { break; }
    }
    Doc::Pages(out)
}

fn odf_pages(xml: &str) -> Doc {
    let re = Regex::new(r"(?s)<text:(h|p)\b[^>]*>(.*?)</text:(?:h|p)>").unwrap();
    let mut out = vec![];
    for c in re.captures_iter(xml) {
        let text = text_of(&c[2]);
        if text.trim().is_empty() { continue; }
        out.push(Block { text, level: if &c[1] == "h" { 2 } else { 0 } });
        if out.len() >= MAX_BLOCKS { break; }
    }
    // a first short line is usually the title
    let n = out.len();
    if let Some(b) = out.first_mut() { if b.level == 0 && b.text.chars().count() < 60 && n > 1 { b.level = 1; } }
    Doc::Pages(out)
}

fn slide_from_paragraphs(paras: Vec<String>) -> Option<Slide> {
    let mut it = paras.into_iter().filter(|p| !p.trim().is_empty());
    let title = it.next()?;
    Some(Slide { title, body: it.collect() })
}

fn pptx(z: &mut zip::ZipArchive<std::fs::File>) -> Doc {
    let mut names: Vec<String> = z.file_names().filter_map(|n| n.ok().map(|c| c.into_owned())).filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml")).collect();
    names.sort_by_key(|n| (n.len(), n.clone()));
    let (p_re, t_re) = (Regex::new(r"(?s)<a:p\b[^>]*>(.*?)</a:p>").unwrap(), Regex::new(r"(?s)<a:t(?: [^>]*)?>(.*?)</a:t>").unwrap());
    let mut slides = vec![];
    for n in names.iter().take(MAX_SLIDES) {
        let Some(xml) = read_part(z, n) else { continue };
        let paras: Vec<String> = p_re.captures_iter(&xml).map(|c| t_re.captures_iter(&c[1]).map(|t| unescape(&t[1])).collect::<String>()).collect();
        slides.push(slide_from_paragraphs(paras).unwrap_or(Slide { title: String::new(), body: vec![] }));
    }
    Doc::Slides(slides)
}

fn odp(xml: &str) -> Doc {
    let (page_re, p_re) = (Regex::new(r"(?s)<draw:page\b[^>]*>(.*?)</draw:page>").unwrap(), Regex::new(r"(?s)<text:p\b[^>]*>(.*?)</text:p>").unwrap());
    let slides = page_re.captures_iter(xml).take(MAX_SLIDES).map(|c| slide_from_paragraphs(p_re.captures_iter(&c[1]).map(|p| text_of(&p[1])).collect()).unwrap_or(Slide { title: String::new(), body: vec![] })).collect();
    Doc::Slides(slides)
}

/// "AB12" -> zero based column of the letters.
pub fn col_of(r: &str) -> usize { r.chars().take_while(|c| c.is_ascii_alphabetic()).fold(0usize, |a, c| a * 26 + (c.to_ascii_uppercase() as usize - 64)).saturating_sub(1) }

fn xlsx(z: &mut zip::ZipArchive<std::fs::File>) -> Option<Doc> {
    let strings: Vec<String> = match read_part(z, "xl/sharedStrings.xml") {
        Some(x) => Regex::new(r"(?s)<si>(.*?)</si>").unwrap().captures_iter(&x).map(|c| text_of(&c[1]).replace('\n', " ")).collect(),
        None => vec![],
    };
    let mut sheets: Vec<String> = z.file_names().filter_map(|n| n.ok().map(|c| c.into_owned())).filter(|n| n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml")).collect();
    sheets.sort_by_key(|n| (n.len(), n.clone()));
    let xml = read_part(z, sheets.first()?)?;
    let (row_re, cell_re, v_re) = (Regex::new(r"(?s)<row\b([^>]*)>(.*?)</row>").unwrap(), Regex::new(r#"(?s)<c\b([^>]*?)(?:/>|>(.*?)</c>)"#).unwrap(), Regex::new(r"(?s)<(?:v|t)(?: [^>]*)?>(.*?)</(?:v|t)>").unwrap());
    let (r_attr, t_attr) = (Regex::new(r#"\br="([A-Z]+)\d+""#).unwrap(), Regex::new(r#"\bt="(\w+)""#).unwrap());
    let mut rows: Vec<Vec<String>> = vec![];
    for row in row_re.captures_iter(&xml).take(MAX_ROWS) {
        let mut cells: Vec<String> = vec![];
        for c in cell_re.captures_iter(&row[2]) {
            let col = r_attr.captures(&c[1]).map(|r| col_of(&r[1])).unwrap_or(cells.len()).min(MAX_COLS - 1);
            while cells.len() <= col { cells.push(String::new()); }
            let raw = c.get(2).and_then(|b| v_re.captures(b.as_str())).map(|v| unescape(&v[1])).unwrap_or_default();
            cells[col] = match t_attr.captures(&c[1]).map(|t| t[1].to_string()).as_deref() { Some("s") => raw.trim().parse::<usize>().ok().and_then(|i| strings.get(i).cloned()).unwrap_or_default(), _ => raw };
        }
        rows.push(cells);
    }
    while rows.last().map(|r| r.iter().all(|c| c.is_empty())).unwrap_or(false) { rows.pop(); }
    Some(Doc::Sheet(rows))
}

fn ods(xml: &str) -> Doc {
    let (row_re, cell_re, p_re) = (Regex::new(r"(?s)<table:table-row\b[^>]*>(.*?)</table:table-row>").unwrap(), Regex::new(r"(?s)<table:(?:covered-)?table-cell\b([^>]*?)(?:/>|>(.*?)</table:(?:covered-)?table-cell>)").unwrap(), Regex::new(r"(?s)<text:p\b[^>]*>(.*?)</text:p>").unwrap());
    let rep = Regex::new(r#"table:number-columns-repeated="(\d+)""#).unwrap();
    let mut rows: Vec<Vec<String>> = vec![];
    for row in row_re.captures_iter(xml) {
        if rows.len() >= MAX_ROWS { break; }
        let mut cells: Vec<String> = vec![];
        for c in cell_re.captures_iter(&row[1]) {
            let text = c.get(2).map(|b| p_re.captures_iter(b.as_str()).map(|p| text_of(&p[1])).collect::<Vec<_>>().join(" ")).unwrap_or_default();
            let n = rep.captures(&c[1]).and_then(|r| r[1].parse::<usize>().ok()).unwrap_or(1).min(if text.is_empty() { 0 } else { MAX_COLS });
            for _ in 0..n.max(if text.is_empty() { 0 } else { 1 }) { if cells.len() < MAX_COLS { cells.push(text.clone()); } }
            if text.is_empty() && !c[1].contains("number-columns-repeated") { if cells.len() < MAX_COLS { cells.push(String::new()); } }
        }
        while cells.last().map(|c| c.is_empty()).unwrap_or(false) { cells.pop(); }
        rows.push(cells);
    }
    while rows.last().map(|r| r.is_empty()).unwrap_or(false) { rows.pop(); }
    Doc::Sheet(rows)
}

// ------------------------------------------------------------------ drawing

const PAPER: Color32 = Color32::from_rgb(252, 252, 252);
const INK: Color32 = Color32::from_rgb(34, 36, 40);
const SOFT: Color32 = Color32::from_rgb(92, 96, 104);

fn font(size: f32, bold: bool) -> FontId { FontId::new(size, if bold { FontFamily::Name("semi".into()) } else { FontFamily::Proportional }) }

/// Draws the document `width` points wide at the cursor of `ui`.
pub fn show(ui: &mut Ui, doc: &Doc, width: f32, pal: &Pal) {
    match doc {
        Doc::Pages(blocks) => pages(ui, blocks, width),
        Doc::Slides(slides) => slides_ui(ui, slides, width, pal),
        Doc::Sheet(rows) => sheet(ui, rows, width),
    }
}

fn paper(ui: &mut Ui, size: egui::Vec2) -> Rect {
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(r.translate(vec2(0.0, 1.5)), 3.0, Color32::from_black_alpha(40));
    ui.painter().rect_filled(r, 3.0, PAPER);
    r
}

fn pages(ui: &mut Ui, blocks: &[Block], width: f32) {
    let (page_h, margin) = (width * 1.414, width * 0.09);
    let body = width * 0.034;
    let mut it = blocks.iter().peekable();
    let mut shown = 0;
    while it.peek().is_some() && shown < 4 {
        let r = paper(ui, vec2(width, page_h));
        let clip = ui.painter().with_clip_rect(r);
        let mut y = r.top() + margin;
        while let Some(b) = it.peek() {
            let (size, bold, gap) = match b.level { 1 => (body * 1.9, true, body * 0.9), 2 => (body * 1.35, true, body * 0.6), _ => (body, false, body * 0.5) };
            let g = clip.layout(b.text.clone(), font(size, bold), INK, width - 2.0 * margin);
            if y + g.size().y > r.bottom() - margin && y > r.top() + margin { break; }
            clip.galley(pos2(r.left() + margin, y), g.clone(), INK);
            y += g.size().y + gap;
            it.next();
        }
        shown += 1;
        ui.add_space(8.0);
    }
    if it.peek().is_some() { ui.label(egui::RichText::new("…more pages not shown").size(11.0).weak()); }
}

fn slides_ui(ui: &mut Ui, slides: &[Slide], width: f32, pal: &Pal) {
    let h = width * 9.0 / 16.0;
    for (i, s) in slides.iter().enumerate() {
        let r = paper(ui, vec2(width, h));
        let clip = ui.painter().with_clip_rect(r);
        let m = width * 0.07;
        clip.rect_filled(Rect::from_min_size(r.min, vec2(width * 0.018, h)), 0.0, pal.accent);
        let tg = clip.layout(if s.title.is_empty() { format!("Slide {}", i + 1) } else { s.title.clone() }, font(width * 0.058, true), INK, width - 2.0 * m);
        clip.galley(pos2(r.left() + m, r.top() + m * 0.8), tg.clone(), INK);
        let mut y = r.top() + m * 0.8 + tg.size().y + width * 0.03;
        for line in s.body.iter().take(12) {
            let g = clip.layout(format!("•  {line}"), font(width * 0.036, false), SOFT, width - 2.0 * m);
            if y + g.size().y > r.bottom() - m * 0.5 { break; }
            clip.galley(pos2(r.left() + m, y), g.clone(), SOFT);
            y += g.size().y + width * 0.012;
        }
        clip.text(pos2(r.right() - 8.0, r.bottom() - 6.0), egui::Align2::RIGHT_BOTTOM, format!("{}", i + 1), font(width * 0.03, false), SOFT);
        ui.add_space(8.0);
    }
}

fn sheet(ui: &mut Ui, rows: &[Vec<String>], width: f32) {
    let ncols = rows.iter().map(|r| r.len()).max().unwrap_or(1).clamp(1, MAX_COLS);
    let rn_w = 26.0;
    let col_w = ((width - rn_w) / ncols.min(5) as f32).clamp(54.0, 150.0);
    let row_h = 20.0;
    let shown_cols = (((width - rn_w) / col_w).floor() as usize).clamp(1, ncols);
    let total = vec2(rn_w + col_w * shown_cols as f32, row_h * (rows.len() + 1) as f32);
    let r = paper(ui, total);
    let p = ui.painter().with_clip_rect(r);
    let grid = Color32::from_rgb(214, 216, 220);
    p.rect_filled(Rect::from_min_size(r.min, vec2(total.x, row_h)), 0.0, Color32::from_rgb(238, 240, 243));
    p.rect_filled(Rect::from_min_size(r.min, vec2(rn_w, total.y)), 0.0, Color32::from_rgb(238, 240, 243));
    for c in 0..shown_cols {
        let letter = { let mut n = c; let mut s = String::new(); loop { s.insert(0, (b'A' + (n % 26) as u8) as char); if n < 26 { break; } n = n / 26 - 1; } s };
        p.text(pos2(r.left() + rn_w + col_w * (c as f32 + 0.5), r.top() + row_h / 2.0), egui::Align2::CENTER_CENTER, letter, font(11.0, true), SOFT);
    }
    for (ri, row) in rows.iter().enumerate() {
        let y = r.top() + row_h * (ri + 1) as f32;
        p.text(pos2(r.left() + rn_w / 2.0, y + row_h / 2.0), egui::Align2::CENTER_CENTER, format!("{}", ri + 1), font(10.5, false), SOFT);
        for (ci, cell) in row.iter().enumerate().take(shown_cols) {
            if cell.is_empty() { continue; }
            let cx = r.left() + rn_w + col_w * ci as f32;
            let numeric = cell.trim().parse::<f64>().is_ok();
            let cell_clip = p.with_clip_rect(Rect::from_min_size(pos2(cx, y), vec2(col_w, row_h)));
            if numeric { cell_clip.text(pos2(cx + col_w - 5.0, y + row_h / 2.0), egui::Align2::RIGHT_CENTER, cell, font(12.0, false), INK); }
            else { cell_clip.text(pos2(cx + 5.0, y + row_h / 2.0), egui::Align2::LEFT_CENTER, cell, font(12.0, ri == 0), INK); }
        }
    }
    for c in 0..=shown_cols { let x = r.left() + rn_w + col_w * c as f32; p.line_segment([pos2(x, r.top()), pos2(x, r.bottom())], Stroke::new(1.0, grid)); }
    for ri in 0..=rows.len() + 1 { let y = r.top() + row_h * ri as f32; p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0, grid)); }
    if ncols > shown_cols { ui.label(egui::RichText::new(format!("{} more columns not shown", ncols - shown_cols)).size(11.0).weak()); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn make(name: &str, parts: &[(&str, &str)]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("ri-docview-{}-{name}", std::process::id()));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        for (n, c) in parts { z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(c.as_bytes()).unwrap(); }
        z.finish().unwrap();
        p
    }
    #[test]
    fn word_documents_keep_headings() {
        let d = make("a.docx", &[("word/document.xml", r#"<w:p><w:pPr><w:pStyle w:val="Title"/></w:pPr><w:r><w:t>Report</w:t></w:r></w:p><w:p><w:r><w:t xml:space="preserve">Hello </w:t></w:r><w:r><w:t>&amp; bye</w:t></w:r></w:p><w:p></w:p><w:p><w:pPr><w:pStyle w:val="Heading2"/></w:pPr><w:r><w:t>Part</w:t></w:r></w:p>"#)]);
        assert_eq!(load(&d, "docx"), Some(Doc::Pages(vec![Block { text: "Report".into(), level: 1 }, Block { text: "Hello & bye".into(), level: 0 }, Block { text: "Part".into(), level: 2 }])));
    }
    #[test]
    fn slides_split_title_and_body_in_order() {
        let s = |t: &str| format!("<p:sld><a:p><a:r><a:t>{t}</a:t></a:r></a:p><a:p><a:r><a:t>point</a:t></a:r></a:p></p:sld>");
        let d = make("b.pptx", &[("ppt/slides/slide10.xml", &s("Ten")), ("ppt/slides/slide2.xml", &s("Two")), ("ppt/slides/slide1.xml", &s("One"))]);
        let Some(Doc::Slides(v)) = load(&d, "pptx") else { panic!("no slides") };
        assert_eq!(v.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), ["One", "Two", "Ten"]);
        assert_eq!(v[0].body, ["point"]);
    }
    #[test]
    fn sheets_resolve_shared_strings_and_gaps() {
        let d = make("c.xlsx", &[("xl/sharedStrings.xml", "<sst><si><t>Name</t></si><si><t>Qty</t></si></sst>"), ("xl/worksheets/sheet1.xml", r#"<sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="s"><v>1</v></c></row><row r="2"><c r="A2"><v>5</v></c><c r="B2"/><c r="C2"><v>7</v></c></row></sheetData>"#)]);
        assert_eq!(load(&d, "xlsx"), Some(Doc::Sheet(vec![vec!["Name".into(), "".into(), "Qty".into()], vec!["5".into(), "".into(), "7".into()]])));
        assert_eq!(col_of("AB12"), 27);
    }
    #[test]
    fn opendocument_text_and_empty_files() {
        let d = make("d.odt", &[("content.xml", "<text:h>Big</text:h><text:p>one<text:tab/>two</text:p>")]);
        assert_eq!(load(&d, "odt"), Some(Doc::Pages(vec![Block { text: "Big".into(), level: 2 }, Block { text: "one\ttwo".into(), level: 0 }])));
        let e = make("e.docx", &[("word/document.xml", "<w:p></w:p>")]);
        assert_eq!(load(&e, "docx"), None);
        assert_eq!(load(&std::env::temp_dir().join("ri-docview-nope.docx"), "docx"), None);
    }
}
