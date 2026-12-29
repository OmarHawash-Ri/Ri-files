// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Single-instance hand-off on Windows through a per-user named pipe. UNTESTED: written against `windows-sys`,
//! never compiled or run (no Windows toolchain on the dev machine). There is no D-Bus here, so other programs cannot ask
//! Ri Files to "show in folder"; only a second `ri-files.exe` launch can pass its folder to the running window.
//!
//! Protocol: a client opens the pipe, writes lines (`F<TAB>path` = open folder, `I<TAB>path` = show item), and closes it.
use super::Req;
use std::{
    io::{Read, Write},
    os::windows::io::{FromRawHandle, RawHandle},
    path::{Path, PathBuf},
    sync::mpsc::Sender,
};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    Storage::FileSystem::PIPE_ACCESS_INBOUND,
    System::Pipes::{ConnectNamedPipe, CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT},
};

fn pipe_name() -> String {
    let user: String = std::env::var("USERNAME").unwrap_or_default().chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
    format!(r"\\.\pipe\ri-files-{user}")
}

fn send_lines(lines: &str) -> bool {
    match std::fs::OpenOptions::new().write(true).open(pipe_name()) {
        Ok(mut f) => f.write_all(lines.as_bytes()).is_ok(),
        Err(_) => false,
    }
}

/// Asks a running instance to open `folder`. True when someone answered (so this process can exit).
pub fn forward(folder: &Path) -> bool { send_lines(&format!("F\t{}\n", folder.display())) }

/// Asks a running instance to show these files in their folders (selected).
pub fn forward_items(items: &[PathBuf]) -> bool {
    send_lines(&items.iter().map(|p| format!("I\t{}\n", p.display())).collect::<String>())
}

fn parse(text: &str) -> Vec<Req> {
    let (mut folders, mut items) = (vec![], vec![]);
    for l in text.lines() {
        match l.split_once('\t') { Some(("F", p)) => folders.push(PathBuf::from(p)), Some(("I", p)) => items.push(PathBuf::from(p)), _ => {} }
    }
    let mut v = vec![];
    if !folders.is_empty() { v.push(Req::Folders(folders)); }
    if !items.is_empty() { v.push(Req::Items(items)); }
    v
}

fn create_instance(name: &[u16]) -> Option<RawHandle> {
    let h = unsafe { CreateNamedPipeW(name.as_ptr(), PIPE_ACCESS_INBOUND, PIPE_TYPE_BYTE | PIPE_WAIT, PIPE_UNLIMITED_INSTANCES, 4096, 4096, 0, std::ptr::null()) };
    if h == INVALID_HANDLE_VALUE { None } else { Some(h as RawHandle) }
}

/// Serves the pipe on a background thread for the life of the process.
pub fn start_retrying(tx: Sender<Req>, notify: crate::jobs::Notify) {
    std::thread::spawn(move || {
        let name = crate::sys::wide_str(&pipe_name());
        let Some(mut cur) = create_instance(&name) else { return };
        loop {
            unsafe { ConnectNamedPipe(cur as _, std::ptr::null_mut()) }; // also "fails" with ERROR_PIPE_CONNECTED when the client was faster: fine
            let this = cur;
            // open the next instance first, so a second launch never finds the pipe missing
            match create_instance(&name) { Some(n) => cur = n, None => return }
            let mut text = String::new();
            let mut f = unsafe { std::fs::File::from_raw_handle(this) }; // closes the handle when dropped
            let _ = f.read_to_string(&mut text);
            drop(f);
            for r in parse(&text) { let _ = tx.send(r); }
            notify();
        }
    });
}

/// Nothing to run: there is no D-Bus activation on Windows.
pub fn daemon() {}
