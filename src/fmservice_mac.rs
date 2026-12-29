// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! One window on macOS: a second `ri-files` launch hands its folder to the running one over a per-user socket.
use super::Req;
use std::{
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::mpsc::Sender,
};

fn socket() -> PathBuf { std::env::temp_dir().join("ri-files.sock") } // TMPDIR is private to the user on macOS

fn send_lines(lines: &str) -> bool { UnixStream::connect(socket()).and_then(|mut s| s.write_all(lines.as_bytes())).is_ok() }

pub fn forward(folder: &Path) -> bool { send_lines(&format!("F\t{}\n", folder.display())) }
pub fn forward_items(items: &[PathBuf]) -> bool { send_lines(&items.iter().map(|p| format!("I\t{}\n", p.display())).collect::<String>()) }

pub fn start_retrying(tx: Sender<Req>, notify: crate::jobs::Notify) {
    std::thread::spawn(move || {
        let path = socket();
        if UnixStream::connect(&path).is_ok() { return; } // another window owns it
        let _ = std::fs::remove_file(&path);
        let Ok(l) = UnixListener::bind(&path) else { return };
        for mut s in l.incoming().flatten() {
            let mut text = String::new();
            let _ = s.read_to_string(&mut text);
            for r in super::parse_lines(&text) { let _ = tx.send(r); }
            notify();
        }
    });
}

pub fn daemon() {}
