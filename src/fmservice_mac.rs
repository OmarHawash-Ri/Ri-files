// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! macOS has no D-Bus: nothing to hand folders to yet, so every launch opens its own window.
use super::Req;
use std::{path::{Path, PathBuf}, sync::mpsc::Sender};

pub fn forward(_folder: &Path) -> bool { false }
pub fn forward_items(_items: &[PathBuf]) -> bool { false }
pub fn start_retrying(_tx: Sender<Req>, _notify: crate::jobs::Notify) {}
pub fn daemon() {}
