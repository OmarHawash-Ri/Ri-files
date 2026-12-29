// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! A little Linux love: which distro and desktop Ri Files is running on, read from the standard
//! `os-release` file, so the same binary can say hello properly on every distro.
use std::{fs, sync::OnceLock};

pub struct Distro {
    /// "Kubuntu 26.10", "Arch Linux", "Fedora Linux 43 (KDE Plasma)" …
    pub name: String,
    /// Lower-case `ID=` (e.g. "arch", "ubuntu"); empty when unknown.
    pub id: String,
    /// "KDE", "GNOME", "Hyprland" … from XDG_CURRENT_DESKTOP; empty when unknown.
    pub desktop: String,
    /// "Wayland" / "X11" / "".
    pub session: &'static str,
}

fn field(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).map(|v| v.trim().trim_matches('"').trim_matches('\'').to_string()).filter(|v| !v.is_empty())
}

fn parse(text: &str, desktop: &str, session_type: &str) -> Distro {
    let name = field(text, "PRETTY_NAME").or_else(|| field(text, "NAME")).unwrap_or_else(|| "Linux".into());
    let id = field(text, "ID").unwrap_or_default().to_lowercase();
    let desktop = desktop.split(':').find(|d| !d.is_empty()).unwrap_or("").to_string();
    let session = match session_type.to_lowercase().as_str() { "wayland" => "Wayland", "x11" => "X11", _ => "" };
    Distro { name, id, desktop, session }
}

pub fn get() -> &'static Distro {
    static D: OnceLock<Distro> = OnceLock::new();
    D.get_or_init(|| {
        let text = fs::read_to_string("/etc/os-release").or_else(|_| fs::read_to_string("/usr/lib/os-release")).unwrap_or_default();
        let name_fallback = if cfg!(target_os = "linux") { "" } else { std::env::consts::OS };
        let mut d = parse(&text, &std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default(), &std::env::var("XDG_SESSION_TYPE").unwrap_or_default());
        if text.is_empty() && !name_fallback.is_empty() { d.name = name_fallback.to_string(); }
        d
    })
}

impl Distro {
    /// One short line for the status bar and About box: "Kubuntu 26.10 · KDE · Wayland".
    pub fn line(&self) -> String {
        let mut s = self.name.clone();
        if !self.desktop.is_empty() { s.push_str(" · "); s.push_str(&self.desktop); }
        if !self.session.is_empty() { s.push_str(" · "); s.push_str(self.session); }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_quoted_and_plain_values() {
        let d = parse("NAME=\"Arch Linux\"\nPRETTY_NAME=\"Arch Linux\"\nID=arch\n", "Hyprland", "wayland");
        assert_eq!((d.name.as_str(), d.id.as_str(), d.desktop.as_str(), d.session), ("Arch Linux", "arch", "Hyprland", "Wayland"));
        assert_eq!(d.line(), "Arch Linux · Hyprland · Wayland");
    }
    #[test]
    fn falls_back_when_empty_or_odd() {
        let d = parse("", "", "tty");
        assert_eq!((d.name.as_str(), d.line().as_str()), ("Linux", "Linux"));
        assert_eq!(parse("ID=debian\nNAME=Debian GNU/Linux", "ubuntu:GNOME", "x11").line(), "Debian GNU/Linux · ubuntu · X11");
        // a key that merely starts with the wanted name must not match
        assert!(field("PRETTY_NAME_X=oops", "PRETTY_NAME").is_none());
    }
}
