// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Dragging files out of the window into other apps: Wayland-only today. On Windows and macOS this is a stub (the OS-level
//! OLE drag source is not implemented), so `DndOut::new` returns `None` and drags stay inside the window.
use std::path::PathBuf;

pub struct DndOut;

impl DndOut {
    pub fn new(_frame: &eframe::Frame, _notify: crate::jobs::Notify) -> Option<DndOut> { None }
    pub fn busy(&self) -> bool { false }
    pub fn start(&self, _paths: &[PathBuf]) -> bool { false }
}

pub fn frame_tick() {}
