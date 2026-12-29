// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
//! What differs between systems, checked for real on each of them (CI runs these on Linux, Windows and macOS).
use std::{fs, path::PathBuf};

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ri-ports-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn seven_zip_round_trip() {
    let d = scratch("7z");
    fs::create_dir_all(d.join("in/sub")).unwrap();
    fs::write(d.join("in/a.txt"), "alpha").unwrap();
    fs::write(d.join("in/sub/資料.txt"), "beta").unwrap();
    let z = d.join("x.7z");
    crate::archive::compress(&[d.join("in")], &z, crate::archive::Format::SevenZ).unwrap();
    let names: Vec<String> = crate::archive::list(&z, "in").unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["a.txt", "sub"]);
    let out = d.join("out");
    crate::archive::extract(&z, &[], &out).unwrap();
    assert_eq!(fs::read_to_string(out.join("in/sub/資料.txt")).unwrap(), "beta");
    let _ = fs::remove_dir_all(d);
}

#[test]
fn checksums_of_a_known_file() {
    let d = scratch("sum");
    fs::write(d.join("abc"), "abc").unwrap();
    let (sha, md) = crate::dialogs::checksums(&d.join("abc"));
    assert_eq!(sha, "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(md, "900150983cd24fb0d6963f7d28e17f72");
    let _ = fs::remove_dir_all(d);
}

/// Chinese, Japanese and Korean names need a font the system really has.
#[test]
#[cfg(any(windows, target_os = "macos"))]
fn finds_fonts_for_cjk() {
    for c in ['中', 'の', '한'] {
        let f = crate::app::pick_system_font(c);
        assert!(f.is_some(), "no system font for {c}");
        println!("{c}: {}", f.unwrap().0);
    }
}

#[test]
#[cfg(any(windows, target_os = "macos"))]
fn delete_then_undo() {
    let d = scratch("trash");
    let f = d.join("ri trash check 資料.txt");
    fs::write(&f, "keep me").unwrap();
    crate::trash::trash(std::slice::from_ref(&f)).unwrap();
    assert!(!f.exists());
    assert!(crate::trash::list().iter().any(|i| i.orig.file_name() == f.file_name()), "not in the Trash view");
    crate::trash::restore_original(&f).unwrap();
    assert_eq!(fs::read_to_string(&f).unwrap(), "keep me");
    let _ = fs::remove_dir_all(d);
}

#[test]
#[cfg(any(windows, target_os = "macos"))]
fn lists_the_system_disk() {
    let drives = crate::drives::scan();
    assert!(drives.iter().any(|d| d.mount.as_ref().is_some_and(|m| m.parent().is_none()) && d.size > 0), "{drives:?}");
}

#[test]
#[cfg(target_os = "macos")]
fn opens_a_file() {
    let d = scratch("open");
    fs::write(d.join("note.txt"), "hi").unwrap();
    crate::apps::open_default(&d.join("note.txt")).unwrap();
    assert!(!crate::apps::all_apps().is_empty());
}
