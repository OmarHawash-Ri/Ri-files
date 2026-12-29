// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Built-in PDF page pictures (the `hayro` renderer), used where Poppler is not installed. It runs as `ri-files --pdf-pages`
//! in a separate process, so a file that trips up the renderer only loses its own preview.
use std::path::Path;

const PAGES: usize = 8;
const WIDTH: f32 = 640.0;

/// Writes `p01.png`… into `dir`; returns the page count of the document.
pub fn render(pdf: &Path, dir: &Path) -> Option<usize> {
    use hayro::{hayro_interpret::InterpreterSettings, hayro_syntax::Pdf, vello_cpu::color::palette::css::WHITE, PixmapSettings, RenderCache, RenderSettings};
    let doc = Pdf::new(std::fs::read(pdf).ok()?).ok()?;
    let (cache, settings, render) = (RenderCache::new(), InterpreterSettings::default(), RenderSettings::default());
    let pages = doc.pages();
    for (i, page) in pages.iter().take(PAGES).enumerate() {
        let scale = WIDTH / page.render_dimensions().0.max(1.0);
        let pix = hayro::render(page, &cache, &settings, &render, &PixmapSettings { x_scale: scale, y_scale: scale, bg_color: WHITE });
        std::fs::write(dir.join(format!("p{:02}.png", i + 1)), pix.into_png().ok()?).ok()?;
    }
    Some(pages.len())
}

/// Runs `render` in a child process and returns the page count.
pub fn render_apart(pdf: &Path, dir: &Path) -> Option<u32> {
    let mut c = std::process::Command::new(std::env::current_exe().ok()?);
    c.arg("--pdf-pages").arg(pdf).arg(dir).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    String::from_utf8_lossy(&c.output().ok()?.stdout).trim().parse().ok()
}
