// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! Customizable keyboard shortcuts. Every command here can be rebound in Settings; navigation keys (arrows, Enter, Home/End…) stay fixed.
use crate::{app::App, config::Config, model::*};
use eframe::egui::{Key, Modifiers};

pub struct Action { pub id: &'static str, pub label: &'static str, pub default: &'static str, pub global: bool, pub run: fn(&mut App) }

pub fn key_name(k: Key) -> String {
    match k {
        Key::ArrowUp => "Up".into(), Key::ArrowDown => "Down".into(), Key::ArrowLeft => "Left".into(), Key::ArrowRight => "Right".into(),
        Key::Num0 => "0".into(), Key::Num1 => "1".into(), Key::Num2 => "2".into(), Key::Num3 => "3".into(), Key::Num4 => "4".into(),
        Key::Num5 => "5".into(), Key::Num6 => "6".into(), Key::Num7 => "7".into(), Key::Num8 => "8".into(), Key::Num9 => "9".into(),
        k => format!("{k:?}"),
    }
}

pub fn combo(key: Key, m: Modifiers) -> String {
    let mut s = String::new();
    if m.ctrl || m.command { s.push_str("Ctrl+"); }
    if m.alt { s.push_str("Alt+"); }
    if m.shift { s.push_str("Shift+"); }
    s.push_str(&key_name(key));
    s
}

pub fn effective<'a>(cfg: &'a Config, a: &'a Action) -> &'a str { cfg.shortcuts.get(a.id).map(|s| s.as_str()).unwrap_or(a.default) }

pub fn find(cfg: &Config, combo: &str) -> Option<&'static Action> { ACTIONS.iter().find(|a| effective(cfg, a) == combo) }

/// Binds `combo` to `id`; whoever had it loses it (so no combination ever triggers two commands).
pub fn set(cfg: &mut Config, id: &str, combo: &str) {
    for a in ACTIONS { if a.id != id && effective(cfg, a) == combo { cfg.shortcuts.insert(a.id.to_string(), String::new()); } }
    cfg.shortcuts.insert(id.to_string(), combo.to_string());
}

pub fn reset(cfg: &mut Config, id: &str) {
    cfg.shortcuts.remove(id);
    // a reset must not steal a combination another command now uses
    if let Some(a) = ACTIONS.iter().find(|a| a.id == id) { let d = a.default; for o in ACTIONS { if o.id != id && effective(cfg, o) == d { cfg.shortcuts.insert(id.to_string(), String::new()); } } }
}

fn sel(a: &mut App) -> Vec<std::path::PathBuf> { a.panes[a.focus].tab().selection() }
fn cwd(a: &mut App) -> std::path::PathBuf { a.panes[a.focus].tab().path.clone() }

pub static ACTIONS: &[Action] = &[
    Action { id: "palette", label: "Command palette", default: "Ctrl+K", global: true, run: |a| a.cmds.push(Cmd::Palette) },
    Action { id: "edit_path", label: "Edit path", default: "Ctrl+L", global: true, run: |a| a.cmds.push(Cmd::EditPath) },
    Action { id: "filter", label: "Filter this folder", default: "Ctrl+F", global: true, run: |a| a.cmds.push(Cmd::FocusFilter) },
    Action { id: "search", label: "Search subfolders", default: "Ctrl+Shift+F", global: true, run: |a| a.cmds.push(Cmd::StartSearch) },
    Action { id: "new_tab", label: "New tab", default: "Ctrl+T", global: true, run: |a| { let p = cwd(a); a.cmds.push(Cmd::NewTab(p)) } },
    Action { id: "close_tab", label: "Close tab", default: "Ctrl+W", global: true, run: |a| { let (p, t) = (a.focus, a.panes[a.focus].active); a.cmds.push(Cmd::CloseTab(p, t)) } },
    Action { id: "next_tab", label: "Next tab", default: "Ctrl+Tab", global: true, run: |a| { let p = &a.panes[a.focus]; let n = (p.active + 1) % p.tabs.len(); let f = a.focus; a.cmds.push(Cmd::SelectTab(f, n)) } },
    Action { id: "prev_tab", label: "Previous tab", default: "Ctrl+Shift+Tab", global: true, run: |a| { let p = &a.panes[a.focus]; let n = (p.active + p.tabs.len() - 1) % p.tabs.len(); let f = a.focus; a.cmds.push(Cmd::SelectTab(f, n)) } },
    Action { id: "rename", label: "Rename", default: "F2", global: false, run: |a| { let s = sel(a); if s.len() == 1 { a.cmds.push(Cmd::Rename(s[0].clone())) } else if s.len() > 1 { a.cmds.push(Cmd::BatchRename) } } },
    Action { id: "batch_rename", label: "Batch rename", default: "Ctrl+M", global: false, run: |a| a.cmds.push(Cmd::BatchRename) },
    Action { id: "trash", label: "Move to Trash", default: "Delete", global: false, run: |a| { let s = sel(a); if s.is_empty() { return; } if is_trash(&a.panes[a.focus].tab().path) { a.cmds.push(Cmd::DeleteTrash(s)) } else { a.cmds.push(Cmd::Trash(s)) } } },
    Action { id: "delete_forever", label: "Delete permanently", default: "Shift+Delete", global: false, run: |a| { let s = sel(a); if !s.is_empty() { if is_trash(&a.panes[a.focus].tab().path) { a.cmds.push(Cmd::DeleteTrash(s)) } else { a.cmds.push(Cmd::DeleteForever(s)) } } } },
    Action { id: "quick_look", label: "Quick look", default: "F3", global: false, run: |a| a.cmds.push(Cmd::QuickLook) },
    Action { id: "terminal", label: "Open terminal here", default: "F4", global: false, run: |a| { let p = cwd(a); a.cmds.push(Cmd::OpenTerminal(p)) } },
    Action { id: "refresh", label: "Refresh (copy to other pane in split view)", default: "F5", global: false, run: |a| { if a.cfg.split { a.cmds.push(Cmd::CopyToOther) } else { a.cmds.push(Cmd::Refresh) } } },
    Action { id: "refresh2", label: "Refresh", default: "Ctrl+R", global: false, run: |a| a.cmds.push(Cmd::Refresh) },
    Action { id: "move_other", label: "Move to other pane", default: "F6", global: false, run: |a| a.cmds.push(Cmd::MoveToOther) },
    Action { id: "switch_pane", label: "Switch pane (split view)", default: "Tab", global: false, run: |a| { if a.cfg.split { let f = 1 - a.focus; a.cmds.push(Cmd::FocusPane(f)) } } },
    Action { id: "preview", label: "Toggle preview pane", default: "F11", global: false, run: |a| a.cmds.push(Cmd::TogglePreview) },
    Action { id: "sidebar", label: "Toggle sidebar", default: "Ctrl+B", global: false, run: |a| a.cmds.push(Cmd::ToggleSidebar) },
    Action { id: "split", label: "Toggle split view", default: "Ctrl+Shift+D", global: false, run: |a| a.cmds.push(Cmd::ToggleSplit) },
    Action { id: "hidden", label: "Show / hide hidden files", default: "Ctrl+H", global: false, run: |a| a.cmds.push(Cmd::ToggleHidden) },
    Action { id: "select_all", label: "Select all", default: "Ctrl+A", global: false, run: |a| a.cmds.push(Cmd::SelectAll) },
    Action { id: "invert", label: "Invert selection", default: "Ctrl+I", global: false, run: |a| a.cmds.push(Cmd::InvertSel) },
    Action { id: "undo", label: "Undo", default: "Ctrl+Z", global: false, run: |a| a.cmds.push(Cmd::Undo) },
    Action { id: "redo", label: "Redo", default: "Ctrl+Y", global: false, run: |a| a.cmds.push(Cmd::Redo) },
    Action { id: "redo2", label: "Redo (alternate)", default: "Ctrl+Shift+Z", global: false, run: |a| a.cmds.push(Cmd::Redo) },
    Action { id: "new_folder", label: "New folder", default: "Ctrl+Shift+N", global: false, run: |a| a.cmds.push(Cmd::NewFolder) },
    Action { id: "new_window", label: "New window", default: "Ctrl+N", global: false, run: |a| a.cmds.push(Cmd::NewWindow) },
    Action { id: "convert", label: "Convert images", default: "Ctrl+Shift+E", global: false, run: |a| a.cmds.push(Cmd::Convert) },
    Action { id: "properties", label: "Properties", default: "Alt+Enter", global: false, run: |a| { let s = sel(a); let s = if s.is_empty() { vec![cwd(a)] } else { s }; a.cmds.push(Cmd::Properties(s)) } },
    Action { id: "open_new_tab", label: "Open folder in new tab", default: "Ctrl+Enter", global: false, run: |a| { if let Some(e) = a.panes[a.focus].tab().cursor_entry() { let p = e.path.clone(); a.cmds.push(Cmd::OpenNewTab(p)) } } },
    Action { id: "up", label: "Up one folder", default: "Alt+Up", global: false, run: |a| a.cmds.push(Cmd::Up) },
    Action { id: "back", label: "Back", default: "Alt+Left", global: false, run: |a| a.cmds.push(Cmd::Back) },
    Action { id: "forward", label: "Forward", default: "Alt+Right", global: false, run: |a| a.cmds.push(Cmd::Forward) },
    Action { id: "view_details", label: "View: details", default: "Ctrl+1", global: false, run: |a| a.cmds.push(Cmd::SetView(ViewMode::Details)) },
    Action { id: "view_grid", label: "View: grid", default: "Ctrl+2", global: false, run: |a| a.cmds.push(Cmd::SetView(ViewMode::Grid)) },
    Action { id: "view_list", label: "View: list", default: "Ctrl+3", global: false, run: |a| a.cmds.push(Cmd::SetView(ViewMode::List)) },
    Action { id: "view_columns", label: "View: columns", default: "Ctrl+4", global: false, run: |a| a.cmds.push(Cmd::SetView(ViewMode::Columns)) },
    Action { id: "view_photos", label: "View: photos", default: "Ctrl+5", global: false, run: |a| a.cmds.push(Cmd::SetView(ViewMode::Photos)) },
];
