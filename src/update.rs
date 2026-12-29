// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! "Check for updates" in Settings: asks GitHub for the newest release. It only runs when the button is pressed.
use std::sync::Mutex;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PAGE: &str = "https://github.com/OmarHawash-Ri/Ri-files/releases/latest";
const API: &str = "https://api.github.com/repos/OmarHawash-Ri/Ri-files/releases/latest";

#[derive(Clone, PartialEq)]
pub enum State { Idle, Checking, Latest, Newer(String), Failed(&'static str) }

static STATE: Mutex<State> = Mutex::new(State::Idle);

pub fn state() -> State { STATE.lock().map(|s| s.clone()).unwrap_or(State::Idle) }
fn set(to: State) { if let Ok(mut s) = STATE.lock() { *s = to; } }

/// Checks on its own thread and wakes the window when the answer is in.
pub fn check(ctx: eframe::egui::Context) {
    if state() == State::Checking { return; }
    set(State::Checking);
    std::thread::spawn(move || { set(ask()); ctx.request_repaint(); });
}

fn ask() -> State {
    // curl ships with Linux desktops, macOS and Windows 10 and newer, so no web library is built in
    let mut c = std::process::Command::new("curl");
    c.args(["-sS", "-L", "-m", "15", "-A", "Ri-Files", "-w", "\n%{http_code}", API]);
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); } // no console window
    let Ok(out) = c.output() else { return State::Failed("Could not check: curl is not installed") };
    if !out.status.success() { return State::Failed("Could not reach GitHub. Are you online?"); }
    let text = String::from_utf8_lossy(&out.stdout);
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", ""));
    match code.trim() {
        "200" => {}
        "404" => return State::Failed("No public release yet"),
        _ => return State::Failed("GitHub did not answer. Try again later."),
    }
    let tag = serde_json::from_str::<serde_json::Value>(body).ok().and_then(|v| v["tag_name"].as_str().map(str::to_owned));
    match tag {
        Some(tag) if newer(&tag, VERSION) => State::Newer(tag.trim_start_matches('v').to_owned()),
        Some(_) => State::Latest,
        None => State::Failed("GitHub sent something unexpected"),
    }
}

/// True when version `a` ("v0.10.0") comes after `b` ("0.9.1").
fn newer(a: &str, b: &str) -> bool {
    let parts = |s: &str| s.trim_start_matches('v').split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    parts(a) > parts(b)
}

#[cfg(test)]
mod tests {
    #[test]
    fn versions_compare_as_numbers() {
        assert!(super::newer("v0.10.0", "0.9.1"));
        assert!(!super::newer("v0.7.1", "0.7.1"));
        assert!(!super::newer("v0.7.0", "0.7.1"));
    }
}
