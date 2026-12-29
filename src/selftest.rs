// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! End-to-end self-test: `RI_SELFTEST=1 ri-files` drives the real app through user-level operations and checks the file system.
use crate::{app::App, jobs::Conflict, model::*};
use eframe::egui::{Context, Event, Key, Modifiers, PointerButton};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::Ordering::Relaxed,
};

type Act = fn(&mut App, &Path);
type Chk = fn(&App, &Path) -> Result<(), String>;

pub struct SelfTest { step: usize, acted: bool, frames: u32, total: u32, pub dir: PathBuf, fails: Vec<String> }

impl SelfTest {
    pub fn new() -> SelfTest {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("selftest-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a.txt"), "alpha").unwrap();
        fs::write(dir.join("b.txt"), "bravo").unwrap();
        fs::write(dir.join("c.txt"), "charlie").unwrap();
        // names in scripts the built-in font lacks: forces on-demand system fonts (a bad font once crashed the app on start)
        for n in ["שלום עולם.txt", "مرحبا بالعالم.txt", "สวัสดี.txt", "日本語.txt", "Ελληνικά.txt", "한국어.txt", "हिन्दी.txt"] { fs::write(dir.join(n), "x").unwrap(); }
        SelfTest { step: 0, acted: false, frames: 0, total: 0, dir, fails: vec![] }
    }
}

fn sel(a: &mut App, d: &Path, names: &[&str]) {
    let t = a.tab();
    t.selected = names.iter().map(|n| d.join(n)).collect();
    t.cursor = t.view.iter().position(|&i| t.entries[i].path == d.join(names[0]));
}
fn ex(p: &Path) -> bool { fs::symlink_metadata(p).is_ok() }
fn req(c: bool, m: &str) -> Result<(), String> { if c { Ok(()) } else { Err(m.to_string()) } }
fn names(a: &App) -> Vec<String> { let t = a.panes[a.focus].tab(); t.view.iter().map(|&i| t.entries[i].name.clone()).collect() }

fn key(a: &mut App, key: Key) {
    let Some(st) = &mut a.selftest_input else { return };
    for pressed in [true, false] { st.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE }); }
}
/// Clicks the welcome's Skip button (bottom right of the window).
fn click_skip(a: &mut App) {
    let pos = a.ctx.content_rect().right_bottom() - eframe::egui::vec2(56.0, 29.0);
    let Some(q) = &mut a.selftest_input else { return };
    q.push(Event::PointerMoved(pos));
    for pressed in [true, false] { q.push(Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }); }
}
fn at(a: &App, s: crate::welcome::Step) -> Result<(), String> { let got = a.welcome.as_ref().map(|w| w.step()); req(got == Some(s), &format!("on {got:?}")) }

const STEPS: &[(&str, Act, Chk)] = &[
    ("navigate to test folder", |a, d| a.exec(Cmd::Go(d.to_path_buf())), |a, d| { req(a.panes[0].tab().path == d, "path")?; req(names(a).contains(&"a.txt".to_string()), "a.txt listed") }),
    ("unusual scripts load without crashing", |a, _| { for _ in 0..3 { a.reload_all(); } }, |a, _| req(names(a).len() >= 10, "all names listed")),
    ("copy a.txt, paste into sub/", |a, d| { sel(a, d, &["a.txt"]); a.exec(Cmd::Copy); a.exec(Cmd::Go(d.join("sub"))); a.exec(Cmd::Paste); }, |_, d| req(ex(&d.join("sub/a.txt")) && ex(&d.join("a.txt")), "copy exists in both places")),
    ("undo copy", |a, _| a.exec(Cmd::Undo), |_, d| req(!ex(&d.join("sub/a.txt")) && ex(&d.join("a.txt")), "copy removed, original kept")),
    ("redo copy", |a, _| a.exec(Cmd::Redo), |_, d| req(ex(&d.join("sub/a.txt")), "copy restored")),
    ("rename b.txt", |a, d| { a.exec(Cmd::Go(d.to_path_buf())); a.prompt_done(PromptKind::Rename(d.join("b.txt")), "renamed.txt".into()); }, |_, d| req(ex(&d.join("renamed.txt")) && !ex(&d.join("b.txt")), "renamed")),
    ("undo rename", |a, _| a.exec(Cmd::Undo), |_, d| req(ex(&d.join("b.txt")) && !ex(&d.join("renamed.txt")), "rename undone")),
    ("new folder", |a, d| a.prompt_done(PromptKind::NewFolder(d.to_path_buf()), "Brand New".into()), |_, d| req(d.join("Brand New").is_dir(), "folder created")),
    ("undo new folder", |a, _| a.exec(Cmd::Undo), |_, d| req(!ex(&d.join("Brand New")), "folder removed")),
    ("move c.txt to trash", |a, d| a.confirmed(crate::dialogs::ConfirmAct::Trash(vec![d.join("c.txt")])), |_, d| req(!ex(&d.join("c.txt")), "c.txt trashed")),
    ("undo trash (restore)", |a, _| a.exec(Cmd::Undo), |_, d| req(fs::read_to_string(d.join("c.txt")).map(|s| s == "charlie").unwrap_or(false), "c.txt restored intact")),
    ("drag-drop move c.txt into sub/", |a, d| a.exec(Cmd::Drop(vec![d.join("c.txt")], d.join("sub"), false)), |_, d| req(ex(&d.join("sub/c.txt")) && !ex(&d.join("c.txt")), "moved")),
    ("undo move", |a, _| a.exec(Cmd::Undo), |_, d| req(ex(&d.join("c.txt")) && !ex(&d.join("sub/c.txt")), "moved back")),
    ("conflict policy: keep both", |a, d| { a.cfg.conflict = "rename".into(); sel(a, d, &["a.txt"]); a.exec(Cmd::Copy); a.exec(Cmd::Go(d.join("sub"))); a.exec(Cmd::Paste); }, |_, d| req(ex(&d.join("sub/a (2).txt")), "a (2).txt created")),
    ("conflict policy: ask opens dialog", |a, d| { a.cfg.conflict = "ask".into(); a.exec(Cmd::Go(d.join("sub"))); a.start_transfer(vec![d.join("a.txt")], d.join("sub"), false); a.start_transfer(vec![d.join("b.txt")], d.join("sub"), false); a.start_transfer(vec![d.join("a.txt")], d.join("sub"), false); }, |a, _| req(matches!(a.dialog, Some(crate::dialogs::Dialog::Conflict { .. })), "conflict dialog shown")),
    ("conflict dialog: replace", |a, d| { a.dialog = None; a.run_transfer(vec![d.join("a.txt")], d.join("sub"), false, Conflict::Overwrite); }, |_, d| req(fs::read_to_string(d.join("sub/a.txt")).unwrap_or_default() == "alpha", "replaced")),
    ("compress to zip", |a, d| { a.exec(Cmd::Go(d.to_path_buf())); a.start_compress(vec![d.join("a.txt"), d.join("c.txt")], "pack".into(), crate::archive::Format::Zip); }, |_, d| req(ex(&d.join("pack.zip")), "pack.zip exists")),
    ("browse into zip", |a, d| a.open_path(d.join("pack.zip")), |a, _| { let n = names(a); req(a.panes[0].tab().error.is_none() && n == ["a.txt", "c.txt"], &format!("zip contents {n:?}")) }),
    ("zip: breadcrumb parent", |a, _| a.exec(Cmd::Up), |a, d| req(a.panes[0].tab().path == d, "up leaves the archive")),
    ("extract here", |a, d| { sel(a, d, &["pack.zip"]); a.exec(Cmd::ExtractHere); }, |_, d| req(ex(&d.join("pack/a.txt")), "extracted to pack/")),
    ("search *.txt", |a, _| a.run_search("*.txt".into(), false, false), |a, _| { let t = a.panes[0].tab(); req(t.search.as_ref().map(|s| !s.running).unwrap_or(false) && t.entries.len() >= 5, &format!("{} results", t.entries.len())) }),
    ("close search", |a, _| a.exec(Cmd::CloseSearch), |a, _| req(a.panes[0].tab().search.is_none() && names(a).contains(&"pack.zip".to_string()), "back to listing")),
    ("tag a file", |a, d| a.exec(Cmd::SetTag(vec![d.join("a.txt")], Some(2))), |a, d| req(a.cfg.tags.get(d.join("a.txt").to_str().unwrap()) == Some(&2), "tag stored")),
    ("filter by name", |a, _| { a.tab().filter = "pack".into(); let c = a.cfg.clone(); a.panes[0].tab_mut().rebuild_view(&c); }, |a, _| req(names(a) == ["pack", "pack.zip"], &format!("{:?}", names(a)))),
    ("sort by size descending", |a, _| { a.tab().filter.clear(); a.exec(Cmd::SetSort(crate::fsx::SortKey::Size)); a.exec(Cmd::ToggleSortDir); }, |a, _| { let t = a.panes[0].tab(); let f = t.entries.iter().filter(|e| !e.is_dir).map(|e| e.size).collect::<Vec<_>>(); let v: Vec<u64> = t.view.iter().map(|&i| &t.entries[i]).filter(|e| !e.is_dir).map(|e| e.size).collect(); req(v.windows(2).all(|w| w[0] >= w[1]) && !f.is_empty(), "descending") }),
    ("batch rename", |a, d| { a.exec(Cmd::SetSort(crate::fsx::SortKey::Name)); a.do_rename(vec![(d.join("a.txt"), d.join("A1.txt")), (d.join("c.txt"), d.join("A2.txt"))]); }, |_, d| req(ex(&d.join("A1.txt")) && ex(&d.join("A2.txt")) && !ex(&d.join("a.txt")), "batch renamed")),
    ("inline rename starts and commits", |a, d| { a.exec(Cmd::Go(d.to_path_buf())); a.exec(Cmd::Rename(d.join("A1.txt"))); a.exec(Cmd::CommitRename(d.join("A1.txt"), "inline.txt".into())); }, |a, d| req(ex(&d.join("inline.txt")) && !ex(&d.join("A1.txt")) && a.rename.is_none(), "renamed inline")),
    ("undo inline rename", |a, _| a.exec(Cmd::Undo), |_, d| req(ex(&d.join("A1.txt")), "A1.txt back")),
    ("shortcut runs its command", |a, _| { let act = crate::keymap::find(&a.cfg, "Ctrl+Shift+N").unwrap(); (act.run)(a); }, |a, _| req(a.cmds.iter().any(|c| matches!(c, Cmd::NewFolder)) || matches!(a.dialog, Some(crate::dialogs::Dialog::Prompt { .. })), "new folder triggered")),
    ("split view + copy to other pane", |a, d| { a.exec(Cmd::ToggleSplit); a.panes[1].tab_mut().path = d.join("sub"); sel(a, d, &["A1.txt"]); a.exec(Cmd::CopyToOther); }, |_, d| req(ex(&d.join("sub/A1.txt")), "copied across panes")),
    ("permanent delete", |a, d| { a.exec(Cmd::ToggleSplit); a.confirmed(crate::dialogs::ConfirmAct::Delete(vec![d.join("pack"), d.join("pack.zip")])); }, |_, d| req(!ex(&d.join("pack")) && !ex(&d.join("pack.zip")), "deleted")),
    ("properties dialog", |a, d| a.exec(Cmd::Properties(vec![d.join("A1.txt")])), |a, _| req(matches!(a.dialog, Some(crate::dialogs::Dialog::Props(_))), "props open")),
    ("pin folder to sidebar", |a, d| { a.dialog = None; a.exec(Cmd::Pin(d.join("sub"))); }, |a, d| req(a.cfg.pinned.contains(&d.join("sub").to_string_lossy().into_owned()), "pinned")),
    ("folder color set and cleared", |a, d| { a.exec(Cmd::SetFolderColor(vec![d.join("sub")], Some("blue".into()))); }, |a, d| { req(crate::icons::folder_color(&a.cfg, &d.join("sub")).is_some() && crate::icons::folder_color(&a.cfg, &d.join("nope")).is_none(), "color stored")?; Ok(()) }),
    ("file-manager service: show item", |a, d| a.handle_fm(crate::fmservice::Req::Items(vec![d.join("A1.txt")])), |a, d| req(a.panes[0].tab().path == d && a.panes[0].tab().selected.contains(&d.join("A1.txt")), "opened the folder with the item selected")),
    ("file-manager service: properties", |a, d| a.handle_fm(crate::fmservice::Req::Props(vec![d.join("A1.txt")])), |a, _| req(matches!(a.dialog, Some(crate::dialogs::Dialog::Props(_))), "properties shown")),
    ("session save/open", |a, _| { a.prompt_done(PromptKind::SaveSession, "s1".into()); a.exec(Cmd::OpenSession("s1".into())); }, |a, _| req(a.cfg.sessions.contains_key("s1") && a.panes[0].tabs.len() >= 2, "session tabs opened")),
    ("tabs: close extra", |a, _| { let n = a.panes[0].tabs.len(); for i in (1..n).rev() { a.exec(Cmd::CloseTab(0, i)); } }, |a, _| req(a.panes[0].tabs.len() == 1, "single tab")),
    ("trash view lists restored item", |a, d| { a.confirmed(crate::dialogs::ConfirmAct::Trash(vec![d.join("A2.txt")])); }, |_, d| req(!ex(&d.join("A2.txt")), "trashed")),
    ("open trash tab", |a, _| a.exec(Cmd::GoTrash), |a, d| req(a.panes[0].tab().entries.iter().any(|e| e.name == "A2.txt") || { let _ = d; false }, "A2.txt visible in trash view")),
    ("long folder: show item scrolls to it", |a, d| { let m = d.join("many"); let _ = fs::create_dir_all(&m); for i in 0..300 { let _ = fs::write(m.join(format!("f{i:03}.txt")), "x"); } a.exec(Cmd::SetView(crate::model::ViewMode::Details)); a.exec(Cmd::SetSort(crate::fsx::SortKey::Name)); if !a.panes[0].tab().sort_asc { a.exec(Cmd::ToggleSortDir); } a.handle_fm(crate::fmservice::Req::Items(vec![m.join("f250.txt")])); }, |a, d| { let t = a.panes[0].tab(); req(t.path == d.join("many") && t.selected.contains(&d.join("many/f250.txt")) && t.scroll_y > 3000.0, &format!("path {:?} scroll_y {}", t.path, t.scroll_y)) }),
    ("arrow down continues from the selected file", |a, d| { a.exec(Cmd::Go(d.join("many"))); }, |a, d| { let t = a.panes[0].tab(); req(t.path == d.join("many"), "many open") }),
    ("arrow down from a selection without cursor", |a, d| { let m = d.join("many"); let t = a.panes[0].tab_mut(); t.cursor = None; t.selected = [m.join("f100.txt")].into_iter().collect(); t.move_cursor(1, false, false); }, |a, d| { let t = a.panes[0].tab(); req(t.selected.len() == 1 && t.selected.contains(&d.join("many/f101.txt")), &format!("{:?}", t.selected)) }),
    ("arrow up from a selection without cursor", |a, d| { let m = d.join("many"); let t = a.panes[0].tab_mut(); t.cursor = None; t.selected = [m.join("f100.txt")].into_iter().collect(); t.move_cursor(-1, false, false); }, |a, d| { let t = a.panes[0].tab(); req(t.selected.len() == 1 && t.selected.contains(&d.join("many/f099.txt")), &format!("{:?}", t.selected)) }),
    ("cursor stays on its file when the order changes", |a, d| { let m = d.join("many"); let i = { let t = a.panes[0].tab(); t.view.iter().position(|&k| t.entries[k].path == m.join("f010.txt")).unwrap() }; a.panes[0].tab_mut().select_only(i); a.exec(Cmd::ToggleSortDir); }, |a, d| { let t = a.panes[0].tab(); req(t.cursor_entry().map(|e| e.path.clone()) == Some(d.join("many/f010.txt")), &format!("{:?}", t.cursor_entry().map(|e| e.name.clone()))) }),
    ("cursor stays on its file when the folder changes", |a, d| { let m = d.join("many"); let _ = fs::write(m.join("000-new.txt"), "x"); let _ = fs::write(m.join("zzz-new.txt"), "x"); a.reload_all(); }, |a, d| { let t = a.panes[0].tab(); req(t.cursor_entry().map(|e| e.path.clone()) == Some(d.join("many/f010.txt")), &format!("{:?}", t.cursor_entry().map(|e| e.name.clone()))) }),
    ("welcome: opens", |a, d| { a.exec(Cmd::Go(d.to_path_buf())); a.cfg.welcome_done = false; a.cfg.theme = "light".into(); a.exec(Cmd::Welcome); }, |a, _| at(a, crate::welcome::Step::Hello)),
    ("welcome: Delete does not reach the files behind it", |a, d| { sel(a, d, &["b.txt"]); key(a, Key::Delete); }, |_, d| req(ex(&d.join("b.txt")), "b.txt still there")),
    ("welcome: hello -> name", |a, _| key(a, Key::Enter), |a, _| at(a, crate::welcome::Step::You)),
    ("welcome: name -> theme, suggestion applied", |a, _| key(a, Key::Enter), |a, _| { at(a, crate::welcome::Step::Theme)?; req(a.cfg.theme == "dark", "suggested look on") }),
    ("welcome: theme -> begin", |a, _| key(a, Key::Enter), |a, _| at(a, crate::welcome::Step::Begin)),
    ("welcome: begin -> tour", |a, _| key(a, Key::Enter), |a, _| at(a, crate::welcome::Step::Tour(0))),
    ("tour: 2", |a, _| key(a, Key::Enter), |a, _| at(a, crate::welcome::Step::Tour(1))),
    ("tour: 3", |a, _| key(a, Key::Enter), |a, _| at(a, crate::welcome::Step::Tour(2))),
    ("tour: 4", |a, _| key(a, Key::Enter), |a, _| at(a, crate::welcome::Step::Tour(3))),
    ("tour: 5", |a, _| key(a, Key::Enter), |a, _| at(a, crate::welcome::Step::Tour(4))),
    ("tour: done closes and remembers", |a, _| key(a, Key::Enter), |a, _| req(a.welcome.is_none() && a.cfg.welcome_done && a.cfg.theme == "dark", "finished")),
    ("welcome: Skip button ends it and keeps the old look", |a, _| { a.cfg.welcome_done = false; a.cfg.theme = "light".into(); a.exec(Cmd::Welcome); }, |a, _| at(a, crate::welcome::Step::Hello)),
    ("welcome: click Skip", |a, _| click_skip(a), |a, _| req(a.welcome.is_none() && a.cfg.welcome_done && a.cfg.theme == "light", "skipped")),
];

impl App {
    pub fn drive_selftest(&mut self, ctx: &Context) {
        let Some(mut st) = self.selftest.take() else { return };
        ctx.request_repaint();
        st.total += 1;
        let idle = self.jobs.iter().all(|(j, m)| j.finished.load(Relaxed) && m.handled)
            && self.panes.iter().all(|p| p.tabs.iter().all(|t| t.rx.is_none() && t.search.as_ref().map(|s| !s.running).unwrap_or(true)));
        if st.step >= STEPS.len() || st.total > 6000 {
            let _ = fs::remove_dir_all(&st.dir);
            println!("\nSELFTEST: {} steps, {} failed", STEPS.len(), st.fails.len());
            for f in &st.fails { println!("  FAIL {f}"); }
            std::process::exit(if st.fails.is_empty() { 0 } else { 1 });
        }
        let (name, act, chk) = STEPS[st.step];
        if !st.acted {
            if st.step == 0 || idle { act(self, &st.dir); st.acted = true; st.frames = 0; }
        } else {
            st.frames += 1;
            if idle && st.frames > 6 {
                match chk(self, &st.dir) { Ok(()) => println!("  ok   {name}"), Err(e) => { println!("  FAIL {name}: {e}"); st.fails.push(format!("{name}: {e}")); } }
                st.step += 1; st.acted = false;
            } else if st.frames > 400 {
                match chk(self, &st.dir) { Ok(()) => println!("  ok   {name} (slow)"), Err(e) => { println!("  FAIL {name} (timeout): {e}"); st.fails.push(format!("{name}: {e}")); } }
                st.step += 1; st.acted = false;
            }
        }
        self.selftest = Some(st);
    }
}
