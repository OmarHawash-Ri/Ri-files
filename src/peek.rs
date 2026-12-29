// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Text peek into documents and archives (docx, xlsx, pptx, odf, zip, tar …) without opening them.
use crate::fsx;
use regex::Regex;
use std::{io::Read, path::Path};

const LIMIT: usize = 6000;
const MAX_COL: usize = 63;

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

fn read_part(z: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let mut s = String::new();
    z.by_name(name).ok()?.take(8_000_000).read_to_string(&mut s).ok()?;
    Some(s)
}

fn strip_tags(xml: &str) -> String {
    let re = Regex::new(r"<[^>]+>").unwrap();
    let x = xml.replace("</w:p>", "\n").replace("</text:p>", "\n").replace("</a:p>", "\n").replace("</text:h>", "\n").replace("<w:tab/>", "\t").replace("<w:br/>", "\n");
    unescape(&re.replace_all(&x, ""))
}

/// Column letters ("AB12") -> zero based column index.
fn col_index(r: &str) -> usize {
    r.chars().take_while(|c| c.is_ascii_alphabetic()).fold(0usize, |a, c| a.saturating_mul(26).saturating_add(c.to_ascii_uppercase() as usize - 64)).saturating_sub(1)
}

fn xlsx(z: &mut zip::ZipArchive<std::fs::File>) -> Option<String> {
    let strings: Vec<String> = match read_part(z, "xl/sharedStrings.xml") {
        Some(x) => Regex::new(r"(?s)<si>(.*?)</si>").unwrap().captures_iter(&x).map(|c| strip_tags(&c[1]).replace('\n', " ")).collect(),
        None => vec![],
    };
    let sheet_name = { let mut n: Vec<String> = z.file_names().filter_map(|n| n.ok().map(|c| c.into_owned())).filter(|n| n.starts_with("xl/worksheets/sheet") && n.ends_with(".xml")).collect(); n.sort_by_key(|n| (n.len(), n.clone())); n.into_iter().next()? };
    let xml = read_part(z, &sheet_name)?;
    let (row_re, cell_re, v_re) = (Regex::new(r"(?s)<row\b[^>]*>(.*?)</row>").unwrap(), Regex::new(r#"(?s)<c\b([^>]*?)(?:/>|>(.*?)</c>)"#).unwrap(), Regex::new(r"(?s)<(?:v|t)[^>]*>(.*?)</(?:v|t)>").unwrap());
    let mut out = String::new();
    for row in row_re.captures_iter(&xml).take(60) {
        let mut cells: Vec<String> = vec![];
        for c in cell_re.captures_iter(&row[1]) {
            let attrs = &c[1];
            let r = Regex::new(r#"\br="([A-Z]+)\d+""#).unwrap().captures(attrs).map(|m| col_index(&m[1])).unwrap_or(cells.len()).min(MAX_COL);
            let body = c.get(2).map(|m| m.as_str()).unwrap_or("");
            let raw = v_re.captures(body).map(|m| unescape(&m[1])).unwrap_or_default();
            let val = if attrs.contains(r#"t="s""#) { raw.parse::<usize>().ok().and_then(|i| strings.get(i).cloned()).unwrap_or_default() } else { raw };
            while cells.len() <= r { cells.push(String::new()); }
            cells[r] = val;
        }
        out.push_str(cells.join("  │  ").trim_end_matches(|c: char| c == ' ' || c == '│'));
        out.push('\n');
        if out.len() > LIMIT { break; }
    }
    Some(out)
}

fn zip_listing(p: &Path) -> Option<String> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(p).ok()?).ok()?;
    let total = z.len();
    let mut out = format!("{total} item{} in archive\n\n", if total == 1 { "" } else { "s" });
    for i in 0..total.min(80) {
        let Ok(f) = z.by_index(i) else { continue };
        let n = f.name().map(|c| c.into_owned()).unwrap_or_default();
        if f.is_dir() { out.push_str(&format!("▸ {n}\n")); } else { out.push_str(&format!("  {n}   ({})\n", fsx::human_size(f.size()))); }
    }
    if total > 80 { out.push_str(&format!("\n… and {} more", total - 80)); }
    Some(out)
}

fn archive_listing(p: &Path) -> Option<String> {
    let l = crate::archive::list(p, "").ok()?;
    let mut out = format!("{} item{} at top level\n\n", l.len(), if l.len() == 1 { "" } else { "s" });
    for e in l.iter().take(80) { if e.is_dir { out.push_str(&format!("▸ {}\n", e.name)); } else { out.push_str(&format!("  {}   ({})\n", e.name, fsx::human_size(e.size))); } }
    if l.len() > 80 { out.push_str(&format!("\n… and {} more", l.len() - 80)); }
    Some(out)
}

/// True for formats `peek` can read quickly enough for the UI thread (zip central directory only).
pub fn is_cheap(ext: &str) -> bool { matches!(ext, "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp" | "zip" | "jar" | "apk" | "cbz" | "epub") }

pub fn peek(p: &Path, ext: &str) -> Option<String> {
    let t = match ext {
        "docx" | "pptx" | "odt" | "odp" | "xlsx" | "ods" => {
            let mut z = zip::ZipArchive::new(std::fs::File::open(p).ok()?).ok()?;
            match ext {
                "xlsx" => xlsx(&mut z)?,
                "docx" => strip_tags(&read_part(&mut z, "word/document.xml")?),
                "odt" | "odp" | "ods" => strip_tags(&read_part(&mut z, "content.xml")?),
                _ => {
                    let mut slides: Vec<String> = z.file_names().filter_map(|n| n.ok().map(|c| c.into_owned())).filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml")).collect();
                    slides.sort_by_key(|n| (n.len(), n.clone()));
                    let mut o = String::new();
                    for (i, s) in slides.iter().take(12).enumerate() { o.push_str(&format!("— Slide {} —\n{}\n", i + 1, strip_tags(&read_part(&mut z, s)?).trim())); if o.len() > LIMIT { break; } }
                    o
                }
            }
        }
        "zip" | "jar" | "apk" | "cbz" | "epub" => zip_listing(p)?,
        e if crate::archive::EXTS.contains(&e) || p.to_string_lossy().ends_with(".tar.gz") => archive_listing(p)?,
        _ => return None,
    };
    let t: String = t.lines().map(|l| l.trim_end()).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n").chars().take(LIMIT).collect();
    if t.trim().is_empty() { None } else { Some(t) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make(name: &str, parts: &[(&str, &str)]) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("ri-peek-{}-{name}", std::process::id()));
        let mut z = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        for (n, c) in parts { z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(c.as_bytes()).unwrap(); }
        z.finish().unwrap();
        p
    }

    #[test]
    fn docx_xlsx_pptx_zip() {
        let d = make("a.docx", &[("word/document.xml", "<w:p><w:t>Hello &amp; bye</w:t></w:p><w:p><w:t>Two</w:t></w:p>")]);
        assert_eq!(peek(&d, "docx").unwrap(), "Hello & bye\nTwo");
        let x = make("b.xlsx", &[("xl/sharedStrings.xml", "<sst><si><t>Name</t></si><si><t>Omar</t></si></sst>"), ("xl/worksheets/sheet1.xml", r#"<sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1"><v>7</v></c></row><row r="2"><c r="A2" t="s"><v>1</v></c></row></sheetData>"#)]);
        assert_eq!(peek(&x, "xlsx").unwrap(), "Name  │    │  7\nOmar");
        let s = make("c.pptx", &[("ppt/slides/slide1.xml", "<a:p><a:t>Title</a:t></a:p>")]);
        assert!(peek(&s, "pptx").unwrap().contains("Title"));
        let z = make("d.zip", &[("a/b.txt", "hi")]);
        assert!(peek(&z, "zip").unwrap().contains("a/b.txt"));
    }
}
