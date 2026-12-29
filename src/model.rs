// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Application data model: tabs, panes, commands, dialogs and undo operations.
use crate::{
    config::Config,
    fsx::{self, Entry, Listing, SortKey},
    jobs::Notify,
    search,
};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{channel, Receiver},
        Arc,
    },
};

pub const TRASH: &str = "trash:///";
pub const COMPUTER: &str = "computer:///";

pub fn is_trash(p: &Path) -> bool { p.to_str() == Some(TRASH) }
pub fn is_computer(p: &Path) -> bool { p.to_str() == Some(COMPUTER) }
pub fn is_recent(p: &Path) -> bool { matches!(p.to_str(), Some(crate::recent::FILES) | Some(crate::recent::FOLDERS)) }
pub fn is_special(p: &Path) -> bool { is_trash(p) || is_computer(p) || is_recent(p) }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ViewMode { Details, Grid, List, Columns, Photos }
impl ViewMode {
    pub fn from_str(s: &str) -> ViewMode { match s { "grid" => ViewMode::Grid, "list" => ViewMode::List, "columns" => ViewMode::Columns, "photos" => ViewMode::Photos, _ => ViewMode::Details } }
    pub fn as_str(self) -> &'static str { match self { ViewMode::Details => "details", ViewMode::Grid => "grid", ViewMode::List => "list", ViewMode::Columns => "columns", ViewMode::Photos => "photos" } }
}
pub fn sort_from_str(s: &str) -> SortKey { match s { "size" => SortKey::Size, "modified" => SortKey::Modified, "kind" => SortKey::Kind, _ => SortKey::Name } }
pub fn sort_to_str(k: SortKey) -> &'static str { match k { SortKey::Name => "name", SortKey::Size => "size", SortKey::Modified => "modified", SortKey::Kind => "kind" } }

#[derive(Clone)]
pub struct DragPaths(pub Vec<PathBuf>);

#[derive(Clone)]
pub struct Clip { pub paths: Vec<PathBuf>, pub cut: bool }

#[derive(Clone, Debug)]
pub enum Cmd {
    Go(PathBuf),
    NewTab(PathBuf),
    CloseTab(usize, usize),
    SelectTab(usize, usize),
    Back, Forward, Up, Refresh,
    Open(PathBuf),
    OpenSelected,
    OpenWith(crate::apps::App, Vec<PathBuf>),
    /// Pick any installed app (and optionally make it the default) for these files.
    OpenWithPicker(Vec<PathBuf>),
    SetDefaultApp(crate::apps::App, PathBuf),
    OpenTerminal(PathBuf),
    OpenNewTab(PathBuf),
    Copy, Cut, Paste, PasteInto(PathBuf),
    Trash(Vec<PathBuf>),
    DeleteForever(Vec<PathBuf>),
    Rename(PathBuf),
    NewFolder, NewFile,
    SelectAll, InvertSel, SelectPattern,
    Properties(Vec<PathBuf>),
    BatchRename,
    Compress(crate::archive::Format),
    ExtractHere, ExtractTo,
    Convert,
    CopyPath(Vec<PathBuf>),
    Toast(String),
    SetView(ViewMode),
    SetSort(SortKey),
    ToggleSortDir,
    ToggleHidden,
    /// Shows/hides a layout item or Details column (the key is stored in `Config::hidden_ui`).
    ToggleUi(String),
    /// Show file extensions in Hebrew/Arabic names.
    ToggleExtRtl,
    TogglePreview,
    ToggleSplit,
    ToggleSidebar,
    Pin(PathBuf), Unpin(String),
    SetTag(Vec<PathBuf>, Option<u8>),
    FilterTag(u8),
    Undo, Redo,
    Palette, Settings, Shortcuts, About, Welcome,
    StartSearch,
    CloseSearch,
    QuickLook,
    Drop(Vec<PathBuf>, PathBuf, bool),
    Mount(String), Unmount(String), Eject(String),
    GoTrash, EmptyTrash, RestoreTrash(Vec<PathBuf>), DeleteTrash(Vec<PathBuf>),
    Connect, Disconnect(PathBuf),
    FolderSizes,
    FocusPane(usize),
    CopyToOther, MoveToOther,
    SaveSession, OpenSession(String), DeleteSession(String),
    NewWindow,
    EditPath,
    FocusFilter,
    Escape,
    ShowInFolder(PathBuf),
    OpenSelectedRename,
    CommitRename(PathBuf, String),
    SetFolderColor(Vec<PathBuf>, Option<String>),
    MountDevice(Vec<String>),
    CloudMount(String),
    CloudUnmount(PathBuf),
    CloudSetup,
    RunAction(usize, Vec<PathBuf>, PathBuf),
    DiskUsage(PathBuf),
    TrashSelected,
    PropertiesSelected,
    ToggleDrawer,
    AddToDrawer(Vec<PathBuf>),
    SetPaneLayout(String),
    SaveLayout,
    LoadLayout(String),
    DeleteLayout(String),
    FreeUpSpace,
    AddWebBookmark,
    RemoveWebBookmark(usize),
    KdeSend(String, Vec<PathBuf>),
    SetFolderEmblem(Vec<PathBuf>, Option<String>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PromptKind { Rename(PathBuf), NewFolder(PathBuf), NewFile(PathBuf), SelectPattern, SaveSession, SaveLayout }

#[derive(Clone)]
pub enum UndoOp { Moved(Vec<(PathBuf, PathBuf)>), Trashed(Vec<PathBuf>), Created(Vec<PathBuf>) }

pub struct RenameSt { pub path: PathBuf, pub text: String, pub first: bool }

pub struct Col { pub path: PathBuf, pub entries: Vec<Entry>, pub rx: Option<Receiver<Listing>>, pub scroll_to: Option<PathBuf> }

pub struct SearchSt {
    pub text: String,
    pub content: bool,
    pub regex: bool,
    pub category: String,
    pub recursive: bool,
    pub rx: Option<Receiver<search::Msg>>,
    pub cancel: Arc<AtomicBool>,
    pub running: bool,
    pub scanned: usize,
}

pub struct Tab {
    pub path: PathBuf,
    pub back: Vec<PathBuf>,
    pub fwd: Vec<PathBuf>,
    pub entries: Vec<Entry>,
    pub view: Vec<usize>,
    pub selected: HashSet<PathBuf>,
    pub cursor: Option<usize>,
    pub anchor: Option<usize>,
    pub scroll_to: Option<usize>,
    pub scroll_y: f32,
    pub filter: String,
    pub sort_key: SortKey,
    pub sort_asc: bool,
    pub mode: ViewMode,
    pub loading: bool,
    /// `entries` are already folders first, then by name (see `Listing::sorted`).
    pub presorted: bool,
    pub error: Option<String>,
    pub ms: u128,
    pub rx: Option<Receiver<fsx::Load>>,
    pub edit_path: Option<String>,
    pub focus_path: bool,
    pub focus_filter: bool,
    pub want_select: Option<PathBuf>,
    pub search: Option<SearchSt>,
    pub cols: Vec<Col>,
    pub dir_sizes: std::collections::HashMap<PathBuf, u64>,
    pub tag_filter: Option<u8>,
    pub size_rx: Option<Receiver<(PathBuf, u64)>>,
    pub band: Option<(eframe::egui::Pos2, HashSet<PathBuf>)>,
    pub free: Option<(u64, u64)>,
    pub select_paths: Vec<PathBuf>,
    pub git: Option<String>,
    pub step_v: isize,
    pub step_h: isize,
}

impl Tab {
    pub fn new(path: PathBuf, cfg: &Config) -> Tab {
        Tab {
            path, back: vec![], fwd: vec![], entries: vec![], view: vec![], selected: HashSet::new(), cursor: None, anchor: None, scroll_to: None, scroll_y: 0.0,
            filter: String::new(), sort_key: sort_from_str(&cfg.sort_key), sort_asc: cfg.sort_asc, mode: ViewMode::from_str(&cfg.view), loading: false, presorted: false, error: None, ms: 0,
            rx: None, edit_path: None, focus_path: false, focus_filter: false, want_select: None, search: None, cols: vec![], dir_sizes: Default::default(), tag_filter: None,
            size_rx: None, band: None, free: None, select_paths: vec![], git: None, step_v: 1, step_h: 0,
        }
    }

    pub fn title(&self) -> String {
        if is_trash(&self.path) { return "Trash".into(); }
        if is_computer(&self.path) { return "This PC".into(); }
        if self.path.to_str() == Some(crate::recent::FILES) { return "Recent files".into(); }
        if self.path.to_str() == Some(crate::recent::FOLDERS) { return "Recent folders".into(); }
        if let Some((a, inner)) = crate::archive::split(&self.path) {
            return if inner.is_empty() { a.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() } else { Path::new(&inner).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() };
        }
        if self.path == Path::new("/") { return "/".into(); }
        if Some(self.path.clone()) == dirs::home_dir() { return "Home".into(); }
        self.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| self.path.display().to_string())
    }

    /// Navigate, recording history.
    pub fn go(&mut self, p: PathBuf, notify: &Notify, cfg: &Config) {
        if p != self.path { let cur = std::mem::replace(&mut self.path, p); self.back.push(cur); self.fwd.clear(); }
        self.reload(notify, cfg);
    }
    pub fn go_back(&mut self, notify: &Notify, cfg: &Config) {
        if let Some(p) = self.back.pop() { let cur = std::mem::replace(&mut self.path, p); self.fwd.push(cur); self.reload(notify, cfg); }
    }
    pub fn go_fwd(&mut self, notify: &Notify, cfg: &Config) {
        if let Some(p) = self.fwd.pop() { let cur = std::mem::replace(&mut self.path, p); self.back.push(cur); self.reload(notify, cfg); }
    }
    pub fn go_up(&mut self, notify: &Notify, cfg: &Config) {
        if is_special(&self.path) { return; }
        if let Some(par) = fsx::parent_of(&self.path) {
            self.want_select = Some(self.path.clone());
            self.go(par, notify, cfg);
        }
    }

    /// (Re)load the current directory in the background.
    pub fn reload(&mut self, notify: &Notify, cfg: &Config) {
        // whatever an earlier load still sends is not about what this tab shows next
        self.rx = None;
        self.loading = false;
        self.cancel_search();
        self.error = None;
        self.free = if is_special(&self.path) { None } else { fsx::free_space(&self.path) };
        self.git = if is_special(&self.path) { None } else { fsx::git_branch(&self.path) };
        if is_trash(&self.path) {
            let items = crate::trash::list();
            let entries = items.into_iter().map(|t| {
                let mut e = Entry::from_path(&t.file).unwrap_or_else(|| Entry { name: t.name.clone(), path: t.file.clone(), is_dir: t.is_dir, is_link: false, size: t.size, mtime: 0, mode: 0, hidden: false, ext: String::new() });
                e.name = t.orig.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(t.name);
                e.ext = if e.is_dir { String::new() } else { Path::new(&e.name).extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default() };
                e
            }).collect();
            self.apply(Listing { dir: self.path.clone(), entries, ms: 0, error: None, sorted: false }, cfg);
            return;
        }
        if is_recent(&self.path) {
            let entries = if self.path.to_str() == Some(crate::recent::FILES) { crate::recent::files(cfg) } else { crate::recent::folders(cfg) };
            self.sort_key = SortKey::Modified; self.sort_asc = false;
            self.apply(Listing { dir: self.path.clone(), entries, ms: 0, error: None, sorted: false }, cfg);
            return;
        }
        if is_computer(&self.path) {
            let mut entries = vec![];
            for d in crate::drives::scan() {
                if let Some(m) = &d.mount { let mut e = Entry::from_path(m).unwrap_or_else(|| Entry { name: d.label.clone(), path: m.clone(), is_dir: true, is_link: false, size: 0, mtime: 0, mode: 0, hidden: false, ext: String::new() }); e.name = d.label.clone(); e.size = d.size; e.is_dir = true; entries.push(e); }
            }
            for (label, p) in crate::drives::network_mounts() { if let Some(mut e) = Entry::from_path(&p) { e.name = label; e.is_dir = true; entries.push(e); } }
            self.apply(Listing { dir: self.path.clone(), entries, ms: 0, error: None, sorted: false }, cfg);
            return;
        }
        self.loading = true;
        let (tx, rx) = channel();
        let (p, n) = (self.path.clone(), notify.clone());
        // names without sizes and dates only help in name order, and a reload keeps its complete rows until the new ones are
        let same_folder = self.entries.first().and_then(|e| e.path.parent()) == Some(self.path.as_path());
        let names_first = self.sort_key == SortKey::Name && self.mode != ViewMode::Photos && !same_folder;
        std::thread::spawn(move || fsx::load_or_prefetched(&p, names_first, |l| { let _ = tx.send(l); n(); }));
        self.rx = Some(rx);
        self.sync_columns(notify);
    }

    /// Returns true when a listing arrived.
    pub fn poll(&mut self, cfg: &Config, notify: &Notify) -> bool {
        let mut changed = false;
        let mut applied = false; // `apply` sorts the new listing itself
        if let Some(rx) = &self.rx {
            // `rx` belongs to the latest load of this tab, so everything in it is about `self.path`
            for l in rx.try_iter().collect::<Vec<_>>() {
                applied = true;
                match l {
                    fsx::Load::Names(l) => self.apply(l, cfg),
                    fsx::Load::Full(l) => { self.rx = None; self.loading = false; self.apply(l, cfg); }
                    fsx::Load::Details(d) => {
                        self.rx = None; self.loading = false;
                        for (e, d) in self.entries.iter_mut().zip(d) { e.size = d.size; e.mtime = d.mtime; e.mode = d.mode; e.hidden |= d.hidden; }
                        self.rebuild_view(cfg);
                        crate::sys::release_free_memory();
                    }
                }
            }
        }
        for c in &mut self.cols {
            if let Some(rx) = &c.rx { if let Ok(l) = rx.try_recv() { c.rx = None; c.entries = l.entries; fsx::sort_entries(&mut c.entries, SortKey::Name, true, true); changed = true; } }
        }
        if let Some(rx) = &self.size_rx {
            loop {
                match rx.try_recv() {
                    Ok((p, s)) => { self.dir_sizes.insert(p, s); changed = true; }
                    // every folder is measured: drop the channel
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.size_rx = None; break; }
                    Err(_) => break,
                }
            }
        }
        let mut done_search = false;
        if let Some(s) = &mut self.search {
            if let Some(rx) = &s.rx {
                while let Ok(m) = rx.try_recv() {
                    match m {
                        search::Msg::Batch(b) => { self.entries.extend(b); changed = true; }
                        search::Msg::Done { scanned } => { s.running = false; s.scanned = scanned; done_search = true; changed = true; }
                    }
                }
            }
        }
        if done_search { if let Some(s) = &mut self.search { s.rx = None; } }
        if changed { self.rebuild_view(cfg); }
        let _ = notify;
        changed || applied
    }

    pub fn apply(&mut self, l: Listing, cfg: &Config) {
        self.ms = l.ms;
        self.error = l.error;
        let (cur, anc) = (self.cursor_path(), self.anchor.and_then(|a| self.path_at(a)));
        self.presorted = l.sorted;
        let old = std::mem::replace(&mut self.entries, l.entries);
        if old.len() > 4000 { std::thread::spawn(move || drop(old)); }
        if !self.selected.is_empty() {
            let keep: HashSet<&Path> = self.entries.iter().map(|e| e.path.as_path()).collect();
            self.selected.retain(|p| keep.contains(p.as_path()));
        }
        self.rebuild_view_keeping(cfg, cur, anc);
        if self.rx.is_none() && self.entries.len() > 4000 { crate::sys::release_free_memory(); }
        // a selection with no cursor (e.g. restored by path): put the cursor on it so the arrow keys continue from there
        if self.cursor.is_none() && !self.selected.is_empty() {
            if let Some(i) = self.view.iter().position(|&k| self.selected.contains(&self.entries[k].path)) { self.cursor = Some(i); self.anchor = self.anchor.or(Some(i)); }
        }
        if !self.select_paths.is_empty() {
            let want: HashSet<PathBuf> = std::mem::take(&mut self.select_paths).into_iter().collect();
            if let Some(i) = self.view.iter().position(|&k| want.contains(&self.entries[k].path)) {
                self.selected = self.entries.iter().filter(|e| want.contains(&e.path)).map(|e| e.path.clone()).collect();
                self.cursor = Some(i); self.anchor = Some(i); self.scroll_to = Some(i);
            }
        } else if let Some(w) = self.want_select.take() {
            if let Some(i) = self.view.iter().position(|&k| self.entries[k].path == w) {
                self.selected = [w].into_iter().collect();
                self.cursor = Some(i); self.anchor = Some(i); self.scroll_to = Some(i);
            }
        } else if self.selected.is_empty() { self.cursor = None; self.anchor = None; }
    }

    pub fn rebuild_view(&mut self, cfg: &Config) {
        let (cur, anc) = (self.cursor_path(), self.anchor.and_then(|a| self.path_at(a)));
        self.rebuild_view_keeping(cfg, cur, anc);
    }

    fn path_at(&self, vi: usize) -> Option<PathBuf> { self.view.get(vi).and_then(|&i| self.entries.get(i)).map(|e| e.path.clone()) }
    fn cursor_path(&self) -> Option<PathBuf> { self.cursor.and_then(|c| self.path_at(c)) }

    /// Rebuilds the sorted/filtered view; the cursor and range anchor stay on the same *files*, not the same row numbers.
    fn rebuild_view_keeping(&mut self, cfg: &Config, cur: Option<PathBuf>, anc: Option<PathBuf>) {
        let q = self.filter.to_lowercase();
        let tf = self.tag_filter;
        let idx: Vec<usize> = (0..self.entries.len()).filter(|&i| {
            let e = &self.entries[i];
            (cfg.show_hidden || !e.hidden) && (q.is_empty() || e.name.to_lowercase().contains(&q)) && tf.map(|t| cfg.tags.get(&e.path.to_string_lossy().into_owned()) == Some(&t)).unwrap_or(true)
        }).collect();
        let (k, asc, ff) = (self.sort_key, self.sort_asc, cfg.folders_first);
        let ents = &self.entries;
        let sizes = &self.dir_sizes;
        if self.presorted && k == SortKey::Name && asc && ff { self.set_view(idx, cur, anc); return; }
        // one key per name up front, then sort (entry, key) pairs: far cheaper than comparing names thousands of times
        let mut keyed: Vec<(usize, Vec<u8>)> = fsx::par_map(&idx, |&i| (i, fsx::name_key(&ents[i].name)));
        fsx::par_sort_by(&mut keyed, |(a, ka), (b, kb)| {
            let (x, y) = (&ents[*a], &ents[*b]);
            if ff && x.is_dir != y.is_dir { return y.is_dir.cmp(&x.is_dir); }
            let o = match k {
                SortKey::Name => ka.cmp(kb),
                SortKey::Size => { let sx = if x.is_dir { sizes.get(&x.path).copied().unwrap_or(0) } else { x.size }; let sy = if y.is_dir { sizes.get(&y.path).copied().unwrap_or(0) } else { y.size }; sx.cmp(&sy).then_with(|| ka.cmp(kb)) }
                SortKey::Modified => x.mtime.cmp(&y.mtime).then_with(|| ka.cmp(kb)),
                SortKey::Kind => x.ext.cmp(&y.ext).then_with(|| ka.cmp(kb)),
            };
            if asc { o } else { o.reverse() }
        });
        let idx: Vec<usize> = keyed.into_iter().map(|(i, _)| i).collect();
        self.set_view(idx, cur, anc);
    }

    fn set_view(&mut self, idx: Vec<usize>, cur: Option<PathBuf>, anc: Option<PathBuf>) {
        self.view = idx;
        let find = |p: &Option<PathBuf>| p.as_ref().and_then(|p| self.view.iter().position(|&i| &self.entries[i].path == p));
        let (c, a) = (find(&cur), find(&anc));
        self.cursor = c;
        self.anchor = a.or(c);
    }

    pub fn entry_at(&self, vi: usize) -> Option<&Entry> { self.view.get(vi).map(|&i| &self.entries[i]) }
    pub fn cursor_entry(&self) -> Option<&Entry> { self.cursor.and_then(|c| self.entry_at(c)) }

    pub fn selection(&self) -> Vec<PathBuf> {
        self.view.iter().map(|&i| &self.entries[i]).filter(|e| self.selected.contains(&e.path)).map(|e| e.path.clone()).collect()
    }
    pub fn selected_entries(&self) -> Vec<&Entry> {
        self.view.iter().map(|&i| &self.entries[i]).filter(|e| self.selected.contains(&e.path)).collect()
    }

    pub fn select_only(&mut self, vi: usize) {
        if let Some(e) = self.entry_at(vi) { let p = e.path.clone(); self.selected.clear(); self.selected.insert(p); self.cursor = Some(vi); self.anchor = Some(vi); }
    }
    pub fn toggle(&mut self, vi: usize) {
        if let Some(e) = self.entry_at(vi) { let p = e.path.clone(); if !self.selected.remove(&p) { self.selected.insert(p); } self.cursor = Some(vi); self.anchor = Some(vi); }
    }
    pub fn select_range(&mut self, vi: usize, additive: bool) {
        let a = self.anchor.unwrap_or(vi);
        if !additive { self.selected.clear(); }
        let (lo, hi) = (a.min(vi), a.max(vi));
        for i in lo..=hi.min(self.view.len().saturating_sub(1)) { if let Some(e) = self.entry_at(i) { let p = e.path.clone(); self.selected.insert(p); } }
        self.cursor = Some(vi);
    }
    pub fn select_all(&mut self) { for &i in &self.view { self.selected.insert(self.entries[i].path.clone()); } }
    pub fn clear_selection(&mut self) { self.selected.clear(); }
    pub fn invert(&mut self) {
        let all: HashSet<PathBuf> = self.view.iter().map(|&i| self.entries[i].path.clone()).collect();
        self.selected = all.difference(&self.selected).cloned().collect();
    }
    pub fn move_cursor(&mut self, delta: isize, extend: bool, ctrl: bool) {
        if self.view.is_empty() { return; }
        // no cursor but something selected: continue from the selection (like Dolphin / Explorer), not from the top
        let from_selection = || {
            let pos = self.view.iter().enumerate().filter(|(_, i)| self.selected.contains(&self.entries[**i].path)).map(|(v, _)| v as isize);
            if delta >= 0 { pos.max() } else { pos.min() }
        };
        let cur = self.cursor.map(|c| c as isize).or_else(from_selection).unwrap_or(if delta >= 0 { -1 } else { self.view.len() as isize });
        let n = (cur + delta).clamp(0, self.view.len() as isize - 1) as usize;
        if extend { self.select_range(n, false); } else if ctrl { self.cursor = Some(n); } else { self.select_only(n); }
        self.scroll_to = Some(n);
    }
    pub fn select_pattern(&mut self, pat: &str, add: bool) {
        let mut re = String::from("(?i)^");
        for c in pat.chars() { match c { '*' => re.push_str(".*"), '?' => re.push('.'), c => re.push_str(&regex::escape(&c.to_string())) } }
        re.push('$');
        let Ok(re) = regex::Regex::new(&re) else { return };
        if !add { self.selected.clear(); }
        for &i in &self.view { if re.is_match(&self.entries[i].name) { self.selected.insert(self.entries[i].path.clone()); } }
    }
    pub fn type_ahead(&mut self, s: &str) {
        let s = s.to_lowercase();
        let start = self.cursor.unwrap_or(0);
        let n = self.view.len();
        for k in 0..n {
            let i = (start + k + if s.chars().count() == 1 { 1 } else { 0 }) % n;
            if self.entries[self.view[i]].name.to_lowercase().starts_with(&s) { self.select_only(i); self.scroll_to = Some(i); return; }
        }
    }

    // ---- search ----
    pub fn start_search(&mut self, text: String, content: bool, regex: bool, hidden: bool, notify: &Notify) {
        self.start_search_ext(text, content, regex, hidden, String::new(), true, notify);
    }
    pub fn start_search_ext(&mut self, text: String, content: bool, regex: bool, hidden: bool, category: String, recursive: bool, notify: &Notify) {
        self.cancel_search();
        if text.trim().is_empty() && category.is_empty() { return; }
        self.entries.clear();
        self.presorted = false;
        self.rx = None;
        self.loading = false;
        self.view.clear();
        self.cursor = None;
        self.anchor = None;
        self.selected.clear();
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = channel();
        let root = if is_special(&self.path) { dirs::home_dir().unwrap_or("/".into()) } else { self.path.clone() };
        search::spawn(search::Query { root, text: text.clone(), content, regex, hidden, max: 20000, category: category.clone(), recursive }, cancel.clone(), tx, notify.clone());
        self.search = Some(SearchSt { text, content, regex, category, recursive, rx: Some(rx), cancel, running: true, scanned: 0 });
    }
    pub fn cancel_search(&mut self) {
        if let Some(s) = self.search.take() { s.cancel.store(true, Relaxed); }
    }

    // ---- folder sizes ----
    pub fn compute_folder_sizes(&mut self, notify: &Notify) {
        let dirs: Vec<PathBuf> = self.view.iter().map(|&i| &self.entries[i]).filter(|e| e.is_dir && !self.dir_sizes.contains_key(&e.path)).map(|e| e.path.clone()).collect();
        let (tx, rx) = channel();
        let n = notify.clone();
        std::thread::spawn(move || {
            let never = AtomicBool::new(false);
            for d in dirs { let (b, _, _) = fsx::dir_size(&d, &never); let _ = tx.send((d, b)); n(); }
        });
        self.size_rx = Some(rx);
    }

    // ---- columns view ----
    pub fn sync_columns(&mut self, notify: &Notify) {
        if self.mode != ViewMode::Columns || is_special(&self.path) { return; }
        let mut chain: Vec<PathBuf> = vec![];
        let mut cur = self.path.clone();
        while let Some(p) = fsx::parent_of(&cur) { chain.push(p.clone()); cur = p; if chain.len() >= 4 { break; } }
        chain.reverse();
        let old: Vec<Col> = std::mem::take(&mut self.cols);
        for (i, p) in chain.iter().enumerate() {
            let child = chain.get(i + 1).cloned().unwrap_or_else(|| self.path.clone());
            let mut col = match old.iter().position(|c| &c.path == p) {
                Some(_) => { let mut o: Vec<Col> = vec![]; o.extend(old.iter().filter(|c| &c.path == p).map(|c| Col { path: c.path.clone(), entries: c.entries.clone(), rx: None, scroll_to: None })); o.remove(0) }
                None => {
                    let (tx, rx) = channel();
                    let (pp, n) = (p.clone(), notify.clone());
                    std::thread::spawn(move || { let _ = tx.send(fsx::list_dir(&pp)); n(); });
                    Col { path: p.clone(), entries: vec![], rx: Some(rx), scroll_to: None }
                }
            };
            col.scroll_to = Some(child);
            self.cols.push(col);
        }
    }
}

pub struct Pane { pub tabs: Vec<Tab>, pub active: usize }
impl Pane {
    pub fn tab(&self) -> &Tab { &self.tabs[self.active.min(self.tabs.len() - 1)] }
    pub fn tab_mut(&mut self) -> &mut Tab { let i = self.active.min(self.tabs.len() - 1); &mut self.tabs[i] }
}
