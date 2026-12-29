// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! `org.freedesktop.FileManager1`: the D-Bus service other programs call for "Show in folder" / "Show item properties".
//! Also makes a second `ri-files` launch hand its folder to the running instance instead of opening a new process.
use std::{
    path::PathBuf,
    sync::{mpsc::Sender, Mutex},
};
use super::{parse_uri, to_uri, Req};
use zbus::{blocking::Connection, interface};

const NAME: &str = "org.freedesktop.FileManager1";
const PATH: &str = "/org/freedesktop/FileManager1";

struct Fm { tx: Mutex<Sender<Req>>, notify: crate::jobs::Notify }

fn paths(uris: Vec<String>) -> Vec<PathBuf> { uris.iter().filter_map(|u| parse_uri(u)).collect() }

impl Fm {
    fn send(&self, r: Req) { if let Ok(tx) = self.tx.lock() { let _ = tx.send(r); } (self.notify)(); }
}

#[interface(name = "org.freedesktop.FileManager1")]
impl Fm {
    fn show_folders(&self, uris: Vec<String>, _startup_id: String) { self.send(Req::Folders(paths(uris))); }
    fn show_items(&self, uris: Vec<String>, _startup_id: String) { self.send(Req::Items(paths(uris))); }
    fn show_item_properties(&self, uris: Vec<String>, _startup_id: String) { self.send(Req::Props(paths(uris))); }
}

/// Claims the well-known name. `None` when another file manager (or Ri Files instance) already owns it.
pub fn start(tx: Sender<Req>, notify: crate::jobs::Notify) -> Option<Connection> {
    zbus::blocking::connection::Builder::session().ok()?.name(NAME).ok()?.serve_at(PATH, Fm { tx: Mutex::new(tx), notify }).ok()?.build().ok()
}

/// Asks a running instance to open `folder`. True when someone answered (so this process can exit).
pub fn forward(folder: &std::path::Path) -> bool {
    let Ok(conn) = Connection::session() else { return false };
    // Only hand off when someone already owns the name. Asking an unowned name would make the bus *start* a new
    // ri-files (D-Bus activation), which would ask again: two launches waiting on each other.
    let owned = conn.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "NameHasOwner", &(NAME,))
        .ok().and_then(|m| m.body().deserialize::<bool>().ok()).unwrap_or(false);
    if !owned { return false; }
    conn.call_method(Some(NAME), PATH, Some(NAME), "ShowFolders", &(vec![to_uri(folder)], "")).is_ok()
}

/// Asks a running instance to show these files in their folders (selected). True when someone answered.
pub fn forward_items(items: &[std::path::PathBuf]) -> bool {
    let Ok(conn) = Connection::session() else { return false };
    let owned = conn.call_method(Some("org.freedesktop.DBus"), "/org/freedesktop/DBus", Some("org.freedesktop.DBus"), "NameHasOwner", &(NAME,))
        .ok().and_then(|m| m.body().deserialize::<bool>().ok()).unwrap_or(false);
    if !owned { return false; }
    conn.call_method(Some(NAME), PATH, Some(NAME), "ShowItems", &(items.iter().map(|p| to_uri(p)).collect::<Vec<_>>(), "")).is_ok()
}

/// Claims the service name for a window that has just started. When the system launched `ri-files --daemon` first, that process
/// still holds the name for a moment while it hands over, so keep trying for a few seconds.
pub fn start_retrying(tx: Sender<Req>, notify: crate::jobs::Notify) {
    std::thread::spawn(move || {
        for _ in 0..25 {
            if let Some(conn) = start(tx.clone(), notify.clone()) {
                let _keep = conn;
                loop { std::thread::park(); }
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    });
}

/// `ri-files --daemon`: what D-Bus activation runs. Other programs call this service for more than "show in folder" (KDE's Gwenview asks
/// for a folder's sort order whenever an image is opened), and the system starts the owner of the name to answer. That must not open a
/// window, so this mode has none: it answers, and only a real show-folder / show-item request starts a window (with the items to select).
/// It exits after a few idle seconds.
pub fn daemon() {
    use std::{process::{Command, Stdio}, time::Duration};
    let (tx, rx) = std::sync::mpsc::channel();
    let notify: crate::jobs::Notify = std::sync::Arc::new(|| {});
    let Some(conn) = start(tx, notify) else { return };
    let Ok(req) = rx.recv_timeout(Duration::from_secs(10)) else { return };
    // one window per containing folder, with the files to select; a folder alone just opens
    let mut jobs: Vec<(PathBuf, Vec<PathBuf>)> = vec![];
    let mut add = |folder: PathBuf, item: Option<PathBuf>| {
        match jobs.iter_mut().find(|(f, _)| *f == folder) { Some((_, v)) => v.extend(item), None => jobs.push((folder, item.into_iter().collect())) }
    };
    match req {
        Req::Folders(ps) => for p in ps { if p.is_dir() { add(p, None) } else if let Some(par) = p.parent() { add(par.to_path_buf(), Some(p.clone())) } },
        Req::Items(ps) | Req::Props(ps) => for p in ps { if let Some(par) = p.parent() { add(par.to_path_buf(), Some(p.clone())) } },
    }
    drop(conn); // let the window claim the name
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("ri-files"));
    for (folder, items) in jobs.into_iter().take(4) {
        let mut c = Command::new(&exe);
        c.arg("--new-window").arg(&folder);
        for i in items { let mut a = std::ffi::OsString::from("--select="); a.push(i); c.arg(a); }
        let _ = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        std::thread::sleep(Duration::from_millis(400));
    }
}
