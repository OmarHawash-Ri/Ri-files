// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Dragging files out of the window into Explorer, Finder and other apps (Windows and macOS), with the `drag` crate.
use raw_window_handle::{HandleError, HasWindowHandle, RawWindowHandle, WindowHandle};
use std::path::PathBuf;

struct Window(RawWindowHandle);
impl HasWindowHandle for Window {
    // the handle is the app's one window, which outlives every drag
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> { Ok(unsafe { WindowHandle::borrow_raw(self.0) }) }
}

pub struct DndOut(Window);

impl DndOut {
    pub fn new(frame: &eframe::Frame, _notify: crate::jobs::Notify) -> Option<DndOut> { Some(DndOut(Window(frame.window_handle().ok()?.as_raw()))) }
    pub fn busy(&self) -> bool { false }
    pub fn start(&self, paths: &[PathBuf]) -> bool {
        let files: Vec<PathBuf> = paths.iter().filter_map(|p| std::path::absolute(p).ok()).filter(|p| p.exists()).collect();
        if files.is_empty() { return false; }
        let icon = drag::Image::Raw(include_bytes!("../packaging/icons/hicolor/32x32/apps/ri-files.png").to_vec());
        drag::start_drag(&self.0, drag::DragItem::Files(files), icon, |_, _| {}, drag::Options::default()).is_ok()
    }
}

pub fn frame_tick() {}
