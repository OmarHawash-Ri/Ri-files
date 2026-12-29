// SPDX-License-Identifier: LicenseRef-Ri-Files
// Ri Files, made by Ri (Omar) - https://github.com/OmarHawash-Ri - Copyright (c) 2026. See LICENSE: free to use and build on with credit; copying parts into other projects or AI training is not allowed. [ri-files:OmarHawash-Ri:7f3a91c2]
use crate::{archive, dialogs::{BMode, BatchState}, fsx, jobs::{self, Conflict, Job, Kind}, search};
use std::{fs, path::{Path, PathBuf}, sync::{atomic::AtomicBool, Arc}};

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ri-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}
fn write(p: &Path, s: &str) { if let Some(d) = p.parent() { fs::create_dir_all(d).unwrap(); } fs::write(p, s).unwrap(); }
fn read(p: &Path) -> String { fs::read_to_string(p).unwrap() }
fn job(k: Kind) -> Arc<Job> { Job::new("t", k) }

#[test]
fn natural_sort() {
    let mut v = vec!["file10", "file2", "File1", "file1b", "file01"];
    v.sort_by(|a, b| fsx::natural_cmp(a, b));
    assert_eq!(v, ["File1", "file01", "file1b", "file2", "file10"]);
}

#[test]
fn copy_tree_and_conflicts() {
    let d = tmp("copy");
    write(&d.join("src/a.txt"), "A"); write(&d.join("src/sub/b.txt"), "B"); write(&d.join("dst/a.txt"), "OLD");
    let j = job(Kind::Copy);
    // keep both
    jobs::copy_move(&j, &[d.join("src/a.txt"), d.join("src/sub")], &d.join("dst"), false, Conflict::Rename).unwrap();
    assert_eq!(read(&d.join("dst/a.txt")), "OLD");
    assert_eq!(read(&d.join("dst/a (2).txt")), "A");
    assert_eq!(read(&d.join("dst/sub/b.txt")), "B");
    assert_eq!(j.results.lock().unwrap().len(), 2);
    // overwrite
    jobs::copy_move(&job(Kind::Copy), &[d.join("src/a.txt")], &d.join("dst"), false, Conflict::Overwrite).unwrap();
    assert_eq!(read(&d.join("dst/a.txt")), "A");
    // skip
    write(&d.join("dst/a.txt"), "KEEP");
    jobs::copy_move(&job(Kind::Copy), &[d.join("src/a.txt")], &d.join("dst"), false, Conflict::Skip).unwrap();
    assert_eq!(read(&d.join("dst/a.txt")), "KEEP");
    assert_eq!(jobs::conflicts(&[d.join("src/a.txt")], &d.join("dst")), vec!["a.txt"]);
}

#[test]
fn merge_directories_on_overwrite() {
    let d = tmp("merge");
    write(&d.join("s/x/1.txt"), "1"); write(&d.join("t/x/2.txt"), "2");
    jobs::copy_move(&job(Kind::Copy), &[d.join("s/x")], &d.join("t"), false, Conflict::Overwrite).unwrap();
    assert_eq!(read(&d.join("t/x/1.txt")), "1");
    assert_eq!(read(&d.join("t/x/2.txt")), "2");
}

#[test]
fn move_and_self_copy_rejected() {
    let d = tmp("move");
    write(&d.join("a/f.txt"), "F"); fs::create_dir_all(d.join("b")).unwrap();
    let j = job(Kind::Move);
    jobs::copy_move(&j, &[d.join("a/f.txt")], &d.join("b"), true, Conflict::Rename).unwrap();
    assert!(!d.join("a/f.txt").exists());
    assert_eq!(read(&d.join("b/f.txt")), "F");
    assert_eq!(j.results.lock().unwrap()[0].1, d.join("b/f.txt"));
    assert!(jobs::copy_move(&job(Kind::Copy), &[d.join("a")], &d.join("a/inner"), false, Conflict::Rename).is_err());
}

#[test]
fn large_file_copy_with_verify() {
    let d = tmp("big");
    let data: Vec<u8> = (0..9_000_000u32).map(|i| (i % 251) as u8).collect();
    fs::write(d.join("big.bin"), &data).unwrap();
    fs::create_dir_all(d.join("o")).unwrap();
    let j = job(Kind::Copy);
    j.verify.store(true, std::sync::atomic::Ordering::Relaxed);
    jobs::copy_move(&j, &[d.join("big.bin")], &d.join("o"), false, Conflict::Rename).unwrap();
    assert_eq!(fs::read(d.join("o/big.bin")).unwrap(), data);
    assert!((j.fraction() - 1.0).abs() < 0.01);
}

#[test]
fn cancel_stops_copy() {
    let d = tmp("cancel");
    fs::write(d.join("big.bin"), vec![1u8; 20_000_000]).unwrap(); fs::create_dir_all(d.join("o")).unwrap();
    let j = job(Kind::Copy);
    j.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(jobs::copy_move(&j, &[d.join("big.bin")], &d.join("o"), false, Conflict::Rename), Err("cancelled".into()));
}

#[test]
fn rename_many_swaps() {
    let d = tmp("ren");
    write(&d.join("a"), "A"); write(&d.join("b"), "B");
    jobs::rename_many(&[(d.join("a"), d.join("b")), (d.join("b"), d.join("a"))]).unwrap();
    assert_eq!(read(&d.join("a")), "B"); assert_eq!(read(&d.join("b")), "A");
    // collision with an unrelated file aborts and restores
    write(&d.join("c"), "C");
    assert!(jobs::rename_many(&[(d.join("a"), d.join("c"))]).is_err());
    assert_eq!(read(&d.join("a")), "B");
}

#[test]
fn zip_roundtrip_and_browse() {
    let d = tmp("zip");
    write(&d.join("in/docs/a.txt"), "hello"); write(&d.join("in/docs/deep/b.txt"), "deep"); write(&d.join("in/top.txt"), "top");
    let z = d.join("out.zip");
    archive::compress(&[d.join("in")], &z, archive::Format::Zip).unwrap();
    let root = fsx::list_dir(&archive::join(&z, ""));
    assert_eq!(root.entries.len(), 1); assert!(root.entries[0].is_dir && root.entries[0].name == "in");
    let docs = fsx::list_dir(&archive::join(&z, "in/docs"));
    let mut names: Vec<_> = docs.entries.iter().map(|e| (e.name.clone(), e.is_dir)).collect(); names.sort();
    assert_eq!(names, vec![("a.txt".into(), false), ("deep".into(), true)]);
    assert_eq!(docs.entries.iter().find(|e| e.name == "a.txt").unwrap().size, 5);
    // extract one entry and everything
    archive::extract(&z, &["in/docs/a.txt".into()], &d.join("one")).unwrap();
    assert_eq!(read(&d.join("one/a.txt")), "hello");
    archive::extract(&z, &[], &d.join("all")).unwrap();
    assert_eq!(read(&d.join("all/in/docs/deep/b.txt")), "deep");
    // virtual paths
    let (a, inner) = archive::split(&archive::join(&z, "in/docs")).unwrap();
    assert_eq!(a, z); assert_eq!(inner, "in/docs");
    assert_eq!(fsx::parent_of(&archive::join(&z, "in/docs")).unwrap(), archive::join(&z, "in"));
    assert_eq!(fsx::parent_of(&archive::join(&z, "")).unwrap(), d);
    assert!(archive::split(&d.join("in")).is_none());
}

#[test]
fn tar_gz_roundtrip() {
    let d = tmp("tgz");
    write(&d.join("in/x/y.txt"), "yy"); write(&d.join("in/z.txt"), "zz");
    let t = d.join("o.tar.gz");
    archive::compress(&[d.join("in")], &t, archive::Format::TarGz).unwrap();
    assert!(archive::is_archive(&t));
    let l = fsx::list_dir(&archive::join(&t, "in"));
    assert_eq!(l.entries.len(), 2, "{:?}", l.error);
    archive::extract(&t, &["in/x".into()], &d.join("ex")).unwrap();
    assert_eq!(read(&d.join("ex/x/y.txt")), "yy");
}

#[test]
fn seven_zip_via_cli() {
    if std::process::Command::new("7z").arg("--help").output().is_err() { return; }
    let d = tmp("7z");
    write(&d.join("in/a.txt"), "seven"); write(&d.join("in/sub/b.txt"), "b");
    let z = d.join("o.7z");
    archive::compress(&[d.join("in")], &z, archive::Format::SevenZ).unwrap();
    let l = fsx::list_dir(&archive::join(&z, "in"));
    assert_eq!(l.entries.len(), 2, "{:?}", l.error);
    archive::extract(&z, &["in/a.txt".into()], &d.join("ex")).unwrap();
    assert_eq!(read(&d.join("ex/a.txt")), "seven");
    archive::extract(&z, &[], &d.join("all")).unwrap();
    assert_eq!(read(&d.join("all/in/sub/b.txt")), "b");
}

#[test]
fn zip_slip_is_blocked() {
    use std::io::Write;
    let d = tmp("slip");
    let z = d.join("evil.zip");
    let mut w = zip::ZipWriter::new(fs::File::create(&z).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    w.start_file("../escaped.txt", o).unwrap(); w.write_all(b"x").unwrap();
    w.start_file("ok.txt", o).unwrap(); w.write_all(b"ok").unwrap();
    w.finish().unwrap();
    archive::extract(&z, &[], &d.join("dest")).unwrap();
    assert!(!d.join("escaped.txt").exists());
    assert_eq!(read(&d.join("dest/ok.txt")), "ok");
}

#[test]
fn batch_rename_modes() {
    let paths: Vec<PathBuf> = ["a b.TXT", "c d.txt"].iter().map(|n| PathBuf::from("/x").join(n)).collect();
    let names = |s: &BatchState| s.compute().into_iter().map(|(_, n)| n).collect::<Vec<_>>();
    let mut s = BatchState::new(paths.clone());
    s.find = " ".into(); s.replace = "_".into();
    assert_eq!(names(&s), ["a_b.TXT", "c_d.txt"]);
    s.mode = BMode::Regex; s.find = r"(\w) (\w)".into(); s.replace = "$2-$1".into();
    assert_eq!(names(&s), ["b-a.TXT", "d-c.txt"]);
    s.mode = BMode::Number; s.base = "Img".into(); s.start = 7; s.pad = 3;
    assert_eq!(names(&s), ["Img007.TXT", "Img008.txt"]);
    s.mode = BMode::Case; s.case = 1;
    assert_eq!(names(&s), ["A B.TXT", "C D.txt"]);
    s.case = 2; assert_eq!(names(&s), ["A B.TXT", "C D.txt"]);
    s.mode = BMode::Extension; s.ext = "md".into();
    assert_eq!(names(&s), ["a b.md", "c d.md"]);
    s.mode = BMode::Insert; s.text = "X_".into(); s.at_end = false; s.pos = 0;
    assert_eq!(names(&s), ["X_a b.TXT", "X_c d.txt"]);
}

#[test]
fn listing_large_dir_and_sorting() {
    let d = tmp("many");
    for i in 0..6000 { fs::write(d.join(format!("f{i}.dat")), b"x").unwrap(); }
    fs::create_dir(d.join("zdir")).unwrap();
    let t = std::time::Instant::now();
    let mut l = fsx::list_dir(&d);
    println!("listed {} in {:?}", l.entries.len(), t.elapsed());
    assert_eq!(l.entries.len(), 6001);
    fsx::sort_entries(&mut l.entries, fsx::SortKey::Name, true, true);
    assert_eq!(l.entries[0].name, "zdir");
    assert_eq!(l.entries[1].name, "f0.dat"); assert_eq!(l.entries[2].name, "f1.dat");
    fsx::sort_entries(&mut l.entries, fsx::SortKey::Name, false, true);
    assert_eq!(l.entries[1].name, "f5999.dat");
}

#[test]
fn search_name_glob_and_content() {
    let d = tmp("search");
    write(&d.join("a/photo1.jpg"), "x"); write(&d.join("a/b/photo2.JPG"), "x"); write(&d.join("notes.txt"), "the quick brown fox"); write(&d.join(".hid/ph.jpg"), "x");
    let run = |text: &str, content: bool, hidden: bool| {
        let (tx, rx) = std::sync::mpsc::channel();
        search::spawn(search::Query { root: d.clone(), text: text.into(), content, regex: false, hidden, max: 100, category: String::new(), recursive: true }, Arc::new(AtomicBool::new(false)), tx, Arc::new(|| {}));
        let mut found = vec![];
        loop { match rx.recv().unwrap() { search::Msg::Batch(b) => found.extend(b.into_iter().map(|e| e.name)), search::Msg::Done { .. } => break } }
        found.sort(); found
    };
    assert_eq!(run("*.jpg", false, false), ["photo1.jpg", "photo2.JPG"]);
    assert_eq!(run("photo", false, false).len(), 2);
    assert_eq!(run("*.jpg", false, true).len(), 3);
    assert_eq!(run("quick brown", true, false), ["notes.txt"]);
}

#[test]
fn delete_job_and_unique_name() {
    let d = tmp("del");
    write(&d.join("t/a/b.txt"), "x"); write(&d.join("f.txt"), "x");
    jobs::delete_forever(&job(Kind::Delete), &[d.join("t"), d.join("f.txt")]).unwrap();
    assert!(!d.join("t").exists() && !d.join("f.txt").exists());
    write(&d.join("n.tar.gz"), "");
    assert_eq!(fsx::unique_name(&d, "n.tar.gz"), d.join("n.tar (2).gz"));
    assert_eq!(fsx::unique_name(&d, "fresh"), d.join("fresh"));
}

#[test]
fn trash_helpers() {
    use crate::trash::percent_decode;
    assert_eq!(percent_decode("/home/u/My%20File%C3%A9.txt"), "/home/u/My File\u{e9}.txt");
    assert_eq!(percent_decode("100%"), "100%");
    assert_eq!(crate::apps::parse_uri_list("file:///tmp\r\nhttp://x\r\n").len(), 1);
}

#[test]
fn formatting() {
    assert_eq!(fsx::human_size(0), "0 B"); assert_eq!(fsx::human_size(1536), "1.5 KB"); assert_eq!(fsx::human_size(5 * 1024 * 1024 * 1024), "5.0 GB");
    assert_eq!(fsx::format_time(0), ""); assert_eq!(fsx::format_time(1_700_000_000).len(), 16);
}

#[test]
fn image_convert() {
    let d = tmp("img");
    let img = image::RgbaImage::from_fn(64, 32, |x, y| image::Rgba([x as u8 * 4, y as u8 * 8, 100, 255]));
    img.save(d.join("a.png")).unwrap();
    jobs::convert_job(&job(Kind::Convert), &[d.join("a.png")], jobs::ImgFmt::Jpeg, 80, 32).unwrap();
    let out = image::open(d.join("a.jpg")).unwrap();
    assert_eq!((out.width(), out.height()), (32, 16));
    jobs::convert_job(&job(Kind::Convert), &[d.join("a.png")], jobs::ImgFmt::Webp, 80, 0).unwrap();
    assert!(d.join("a.webp").exists());
}

#[cfg(unix)]
#[test]
fn trash_roundtrip_any_device() {
    if std::process::Command::new("gio").arg("version").output().is_err() { return; }
    let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("ri-trash-test-{}", std::process::id()));
    fs::create_dir_all(&d).unwrap();
    write(&d.join("victim dir/inner.txt"), "keep me"); write(&d.join("solo file.txt"), "solo");
    crate::trash::trash(&[d.join("victim dir"), d.join("solo file.txt")]).unwrap();
    assert!(!d.join("solo file.txt").exists());
    let items = crate::trash::list();
    assert!(items.iter().any(|i| i.orig == d.join("solo file.txt")), "trashed item must be listed with its original path");
    crate::trash::restore_original(&d.join("solo file.txt")).unwrap();
    crate::trash::restore_original(&d.join("victim dir")).unwrap();
    assert_eq!(read(&d.join("solo file.txt")), "solo");
    assert_eq!(read(&d.join("victim dir/inner.txt")), "keep me");
    assert!(crate::trash::restore_original(&d.join("solo file.txt")).is_err());
    let _ = fs::remove_dir_all(&d);
}

fn mk_tab(names: &[&str]) -> crate::model::Tab {
    let cfg = crate::config::Config::default();
    let mut t = crate::model::Tab::new(PathBuf::from("/x"), &cfg);
    t.entries = names.iter().map(|n| fsx::Entry { name: n.to_string(), path: PathBuf::from("/x").join(n), is_dir: n.starts_with("dir"), is_link: false, size: 1, mtime: 0, mode: 0o644, hidden: n.starts_with('.'), ext: String::new() }).collect();
    t.rebuild_view(&cfg);
    t
}

#[test]
fn selection_logic() {
    let mut t = mk_tab(&["b.txt", "a.txt", "dir1", "c.txt", ".hid"]);
    let order: Vec<_> = t.view.iter().map(|&i| t.entries[i].name.clone()).collect();
    assert_eq!(order, ["dir1", "a.txt", "b.txt", "c.txt"], "folders first, hidden excluded");
    t.select_only(1); assert_eq!(t.selection(), [PathBuf::from("/x/a.txt")]);
    t.select_range(3, false); assert_eq!(t.selected.len(), 3);
    t.toggle(2); assert_eq!(t.selected.len(), 2); assert!(!t.selected.contains(Path::new("/x/b.txt")));
    t.invert(); assert_eq!(t.selected.len(), 2); assert!(t.selected.contains(Path::new("/x/b.txt")) && t.selected.contains(Path::new("/x/dir1")));
    t.select_all(); assert_eq!(t.selected.len(), 4);
    t.clear_selection(); assert!(t.selected.is_empty());
    t.cursor = None; t.anchor = None; t.move_cursor(1, false, false); assert_eq!(t.cursor, Some(0));
    t.move_cursor(2, true, false); assert_eq!(t.cursor, Some(2)); assert_eq!(t.selected.len(), 3, "shift-extend from anchor");
    t.move_cursor(-99, false, false); assert_eq!(t.cursor, Some(0));
    t.move_cursor(99, false, false); assert_eq!(t.cursor, Some(3));
    t.select_pattern("*.TXT", false); assert_eq!(t.selected.len(), 3);
    t.type_ahead("c"); assert_eq!(t.cursor_entry().unwrap().name, "c.txt");
    t.filter = "b.".into(); t.rebuild_view(&crate::config::Config::default()); assert_eq!(t.view.len(), 1);
}

#[test]
fn hidden_files_and_tags_filter() {
    let mut cfg = crate::config::Config::default();
    let mut t = mk_tab(&["a", "b", ".h"]);
    cfg.show_hidden = true; t.rebuild_view(&cfg); assert_eq!(t.view.len(), 3);
    cfg.tags.insert("/x/b".into(), 3); t.tag_filter = Some(3); t.rebuild_view(&cfg);
    assert_eq!(t.view.len(), 1); assert_eq!(t.entry_at(0).unwrap().name, "b");
}

#[test]
fn breadcrumb_parent_special_paths() {
    assert_eq!(fsx::parent_of(Path::new("/a/b")).unwrap(), PathBuf::from("/a"));
    assert!(crate::model::is_trash(Path::new(crate::model::TRASH)) && crate::model::is_computer(Path::new(crate::model::COMPUTER)));
    assert!(crate::trash::in_trash(Path::new("/home/u/.local/share/Trash/files/x")) && crate::trash::in_trash(Path::new("/mnt/d/.Trash-1000/files/x")) && !crate::trash::in_trash(Path::new("/home/u/Trash2/x")));
}

#[test]
fn shortcuts_are_unique_and_rebindable() {
    use crate::keymap::*;
    let mut seen = std::collections::HashSet::new();
    for a in ACTIONS { assert!(seen.insert(a.default), "duplicate default shortcut {} ({})", a.default, a.id); }
    let mut cfg = crate::config::Config::default();
    assert_eq!(find(&cfg, "Ctrl+Shift+N").unwrap().id, "new_folder");
    set(&mut cfg, "new_folder", "Ctrl+Shift+M");
    assert_eq!(find(&cfg, "Ctrl+Shift+M").unwrap().id, "new_folder");
    assert!(find(&cfg, "Ctrl+Shift+N").is_none(), "old combo is free");
    // stealing a combination unbinds its previous owner
    set(&mut cfg, "hidden", "Ctrl+Shift+M");
    assert_eq!(find(&cfg, "Ctrl+Shift+M").unwrap().id, "hidden");
    assert_eq!(effective(&cfg, ACTIONS.iter().find(|a| a.id == "new_folder").unwrap()), "");
    reset(&mut cfg, "new_folder");
    assert_eq!(find(&cfg, "Ctrl+Shift+N").unwrap().id, "new_folder");
    assert_eq!(combo(eframe::egui::Key::ArrowLeft, eframe::egui::Modifiers { alt: true, ..Default::default() }), "Alt+Left");
    assert_eq!(combo(eframe::egui::Key::Num3, eframe::egui::Modifiers { ctrl: true, command: true, ..Default::default() }), "Ctrl+3");
    // survives a config round-trip
    let s = serde_json::to_string(&cfg).unwrap(); let back: crate::config::Config = serde_json::from_str(&s).unwrap();
    assert_eq!(back.shortcuts.get("hidden").map(|s| s.as_str()), Some("Ctrl+Shift+M"));
}

#[test]
fn mtp_device_parsing() {
    let sample = "Drive(0): Pixel 7\n  Type: GProxyDrive (GProxyVolumeMonitorMTP)\n  Volume(0): Pixel 7\n    Type: GProxyVolume (GProxyVolumeMonitorMTP)\n    ids:\n     unix-device: '/dev/bus/usb/001/005'\n    can_mount=1\nDrive(1): Camera\n  Type: GProxyDrive (GProxyVolumeMonitorGPhoto2)\n  Volume(0): Canon\n    Type: GProxyVolume (GProxyVolumeMonitorGPhoto2)\n    activation_root=gphoto2://Canon_1/\nDrive(2): Phone2\n  Volume(0): Phone2\n    Type: GProxyVolume (GProxyVolumeMonitorMTP)\n    Mount(0): Phone2 -> mtp://x/\n";
    let d = crate::drives::parse_devices(sample);
    assert_eq!(d.len(), 2, "{d:?}");
    assert_eq!(d[0].name, "Pixel 7"); assert_eq!(d[0].args, ["-d", "/dev/bus/usb/001/005"]);
    assert_eq!(d[1].args, ["gphoto2://Canon_1/"]);
    assert!(crate::drives::cloud_dir("gdrive:").ends_with("ri-files/cloud/gdrive"));
}

#[test]
fn font_validation_protects_against_bad_fonts() {
    assert!(!crate::theme::font_ok(b"definitely not a font", 0));
    assert!(!crate::theme::font_ok(&[], 0));
    let good = include_bytes!("../assets/fonts/IBMPlexSans-Medium.ttf");
    assert!(crate::theme::font_ok(good, 0));
    assert!(!crate::theme::font_ok(good, 262144), "fontconfig's packed variation index is not a valid font number");
}

#[test]
fn rtl_names_hide_only_real_extensions() {
    let cfg = crate::config::Config::default();
    let entry = |name: &str| fsx::Entry { name: name.into(), path: PathBuf::from("/x").join(name), is_dir: false, is_link: false, size: 0, mtime: 0, mode: 0, hidden: false, ext: String::new() };
    let shown = |n: &str| crate::views::shown_name(&entry(n), &cfg).to_string();
    assert_eq!(shown("מסמך חשוב.docx"), "מסמך חשוב");
    assert_eq!(shown("ملف مهم.pdf"), "ملف مهم");
    assert_eq!(shown("ת.ז חאלד הואש"), "ת.ז חאלד הואש", "a dot inside a name is not an extension");
    assert_eq!(shown("שלום"), "שלום");
    assert_eq!(shown("שלום."), "שלום.");
    assert_eq!(shown("report.docx"), "report.docx", "Latin names keep their extension");
    assert_eq!(shown("דוח.tar.gz"), "דוח.tar");
    assert_eq!(shown("בחינה.pdf.pdf"), "בחינה", "a repeated extension goes too");
    let mut on = cfg.clone(); on.show_ext_rtl = true;
    assert_eq!(crate::views::shown_name(&entry("מסמך.docx"), &on), "מסמך.docx");
    let mut dir = entry("תיקייה.v2"); dir.is_dir = true;
    assert_eq!(crate::views::shown_name(&dir, &cfg), "תיקייה.v2", "folders are never trimmed");
}

#[test]
fn name_keys_order_like_natural_cmp() {
    let names = ["", "a", "A", "a1", "a01", "a2", "a10", "a1b", "a1.txt", "a 1", "a-1", "a_1", "1", "01", "2", "10", "file_9.txt", "file_10.txt", "File_2.txt", "z", "é", "É1", "שלום 2", "שלום 10", "a0", "a00b", ".hidden", "~x", "a:"];
    for a in names { for b in names {
        assert_eq!(crate::fsx::name_key(a).cmp(&crate::fsx::name_key(b)), crate::fsx::natural_cmp(a, b), "{a:?} vs {b:?}");
    } }
}

#[cfg(unix)]
#[test]
fn big_listing_is_complete_and_presorted() {
    let d = std::env::temp_dir().join(format!("ri-files-big-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("sub")).unwrap();
    for i in 0..9000 { std::fs::write(d.join(format!("f{i}.txt")), "").unwrap(); }
    std::os::unix::fs::symlink(d.join("sub"), d.join("link")).unwrap();
    let want: Vec<String> = ["link", "sub"].map(String::from).into_iter().chain((0..9000).map(|i| format!("f{i}.txt"))).collect();
    let names = |l: &crate::fsx::Listing| l.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>();
    use crate::fsx::Load;
    // names first: the same order as the full listing, and details that belong to the right entries
    std::fs::write(d.join("f77.txt"), "12345").unwrap();
    crate::fsx::prefetch(d.clone(), true);
    let got = std::cell::RefCell::new(vec![]);
    crate::fsx::load_or_prefetched(&d, true, |l| got.borrow_mut().push(l));
    let full = crate::fsx::list_dir(&d);
    let _ = std::fs::remove_dir_all(&d);
    let got = got.into_inner();
    let [Load::Names(n), Load::Details(det)] = &got[..] else { panic!("expected names, then details") };
    assert_eq!(names(n), want);
    assert_eq!(names(&full), want);
    assert!(n.sorted && full.sorted);
    for ((e, x), f) in n.entries.iter().zip(det).zip(&full.entries) { assert_eq!((e.is_dir, &e.ext, x.size, x.mtime, x.mode), (f.is_dir, &f.ext, f.size, f.mtime, f.mode), "{}", e.name); }
}

// ---------------- regression tests for file-operation bugs ----------------
fn bug_dir(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ri-files-bug-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn put(p: &std::path::Path, text: &str) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, text).unwrap(); }
fn slurp(p: &std::path::Path) -> String { std::fs::read_to_string(p).unwrap_or_else(|_| "<gone>".into()) }
fn transfer(src: &std::path::Path, dest: &std::path::Path, mv: bool, policy: crate::jobs::Conflict) -> std::sync::Arc<crate::jobs::Job> {
    let job = crate::jobs::Job::new("t", crate::jobs::Kind::Copy);
    let _ = crate::jobs::copy_move(&job, &[src.to_path_buf()], dest, mv, policy);
    job
}

#[test]
fn overwrite_never_deletes_a_source_inside_the_target() {
    let d = bug_dir("inside");
    put(&d.join("x/x"), "keep");
    transfer(&d.join("x/x"), &d, true, crate::jobs::Conflict::Overwrite);
    assert_eq!(slurp(&d.join("x/x")), "keep");
}

#[cfg(unix)]
#[test]
fn overwrite_through_a_link_to_the_same_folder_keeps_the_file() {
    let d = bug_dir("alias");
    put(&d.join("real/f"), "keep");
    std::os::unix::fs::symlink(d.join("real"), d.join("alias")).unwrap();
    transfer(&d.join("real/f"), &d.join("alias"), false, crate::jobs::Conflict::Overwrite);
    assert_eq!(slurp(&d.join("real/f")), "keep");
}

#[test]
fn merging_into_a_folder_is_not_recorded_for_undo() {
    let d = bug_dir("merge");
    put(&d.join("src/sub/new"), "n");
    put(&d.join("dst/sub/old"), "o");
    let job = transfer(&d.join("src/sub"), &d.join("dst"), false, crate::jobs::Conflict::Overwrite);
    assert_eq!(slurp(&d.join("dst/sub/new")), "n");
    // undoing a copy trashes what is recorded, which would take `old` with it
    assert!(job.results.lock().unwrap().is_empty());
}

#[test]
fn failed_swap_rename_loses_nothing() {
    let d = bug_dir("rename");
    put(&d.join("a"), "A");
    put(&d.join("b"), "B");
    put(&d.join("c"), "C");
    // a -> b works, b -> c cannot: b's content must survive under some name
    let _ = crate::jobs::rename_many(&[(d.join("a"), d.join("b")), (d.join("b"), d.join("c"))]);
    let mut all: Vec<String> = std::fs::read_dir(&d).unwrap().flatten().map(|e| slurp(&e.path())).collect();
    all.sort();
    assert_eq!(all, ["A", "B", "C"]);
}

#[test]
fn rename_of_a_missing_item_strands_no_temp_files() {
    let d = bug_dir("strand");
    put(&d.join("a"), "A");
    let _ = crate::jobs::rename_many(&[(d.join("a"), d.join("a2")), (d.join("nope"), d.join("n2"))]);
    let names: Vec<String> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert!(names.iter().all(|n| !n.starts_with(".ri-rename")), "{names:?}");
}

#[test]
fn extracting_into_an_existing_folder_overwrites_nothing_and_reports_only_new_items() {
    let d = bug_dir("extract");
    put(&d.join("in/note.txt"), "new");
    crate::archive::compress(&[d.join("in/note.txt")], &d.join("a.zip"), crate::archive::Format::Zip).unwrap();
    put(&d.join("out/note.txt"), "mine");
    put(&d.join("out/other"), "mine too");
    let made = crate::archive::extract(&d.join("a.zip"), &[], &d.join("out")).unwrap();
    assert_eq!(slurp(&d.join("out/note.txt")), "mine");
    assert_eq!(made, [d.join("out/note (2).txt")]);
}

#[test]
fn percent_decode_survives_odd_input() {
    assert_eq!(crate::trash::percent_decode("%aé %"), "%aé %");
}

#[test]
fn rename_cannot_move_an_item_to_another_folder() {
    let d = bug_dir("slash");
    put(&d.join("here/f"), "x");
    std::fs::create_dir_all(d.join("here/sub")).unwrap();
    for name in ["sub/f", "../f", ".."] {
        assert!(crate::jobs::rename_many(&[(d.join("here/f"), d.join("here/f").with_file_name(name))]).is_err(), "{name}");
    }
    assert_eq!(slurp(&d.join("here/f")), "x");
}

#[test]
fn unreadable_settings_are_kept_aside() {
    let d = bug_dir("config");
    put(&d.join("config.json"), "{ not json");
    let _ = crate::config::Config::load_from(&d.join("config.json"));
    assert_eq!(slurp(&d.join("config.json.bad")), "{ not json");
}

#[test]
fn spreadsheet_preview_survives_an_absurd_column() {
    use std::io::Write;
    let d = bug_dir("column");
    let mut z = zip::ZipWriter::new(std::fs::File::create(d.join("a.xlsx")).unwrap());
    z.start_file("xl/worksheets/sheet1.xml", zip::write::SimpleFileOptions::default()).unwrap();
    z.write_all(br#"<row r="1"><c r="ZZZZZZZZZZZZZZZZ1"><v>7</v></c></row>"#).unwrap();
    z.finish().unwrap();
    assert!(crate::peek::peek(&d.join("a.xlsx"), "xlsx").unwrap().contains('7'));
}

#[test]
fn two_windows_keep_each_others_settings() {
    use serde_json::json;
    let base = json!({"theme": "dark", "tags": {"/a": 1, "/b": 2}, "pinned": []});
    // the other window changed the theme and tagged /c; this one untagged /a, tagged /d and pinned a folder
    let mut disk = json!({"theme": "light", "tags": {"/a": 1, "/b": 2, "/c": 3}, "pinned": []});
    crate::config::merge(&mut disk, &base, &json!({"theme": "dark", "tags": {"/b": 2, "/d": 4}, "pinned": ["/p"]}));
    assert_eq!(disk, json!({"theme": "light", "tags": {"/b": 2, "/c": 3, "/d": 4}, "pinned": ["/p"]}));
}

#[cfg(unix)]
#[test]
fn compressing_survives_links_that_loop_or_lead_nowhere() {
    use std::os::unix::fs::symlink;
    let d = bug_dir("loop");
    put(&d.join("a/f"), "x");
    put(&d.join("b/g"), "y");
    symlink(d.join("a"), d.join("a/self")).unwrap();
    symlink(d.join("b"), d.join("a/to-b")).unwrap();
    symlink(d.join("a"), d.join("b/to-a")).unwrap();
    symlink(d.join("nowhere"), d.join("a/dead")).unwrap();
    for (name, fmt) in [("o.zip", crate::archive::Format::Zip), ("o.tar.gz", crate::archive::Format::TarGz)] {
        crate::archive::compress(&[d.join("a")], &d.join(name), fmt).unwrap();
        let out = d.join(format!("out-{name}"));
        crate::archive::extract(&d.join(name), &[], &out).unwrap();
        assert_eq!((slurp(&out.join("a/f")), slurp(&out.join("a/to-b/g"))), ("x".into(), "y".into()));
        assert!(!out.join("a/self").exists() && !out.join("a/dead").exists());
    }
}

#[test]
#[ignore]
fn bench_all() {
    use std::time::Instant;
    let base = PathBuf::from("/tmp/ri-bench-run");
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();

    // 1. Open folder with 100K files
    let d100 = base.join("100k");
    fs::create_dir_all(&d100).unwrap();
    let mut paths100 = Vec::with_capacity(100_000);
    for i in 0..100_000 {
        let p = d100.join(format!("file_{i:06}.txt"));
        fs::File::create(&p).unwrap();
        paths100.push(p);
    }
    let t0 = Instant::now();
    let names_ms = std::cell::Cell::new(0.0f64);
    let full_ms = std::cell::Cell::new(0.0f64);
    let count = std::cell::Cell::new(0usize);
    fsx::load(&d100, true, |ev| match ev {
        fsx::Load::Names(l) => { names_ms.set(t0.elapsed().as_secs_f64() * 1000.0); count.set(l.entries.len()); }
        fsx::Load::Full(l) => { full_ms.set(t0.elapsed().as_secs_f64() * 1000.0); count.set(l.entries.len()); }
        fsx::Load::Details(_) => { full_ms.set(t0.elapsed().as_secs_f64() * 1000.0); }
    });
    println!("BENCH_OPEN_100K: count={} names_first_ms={:.1} full_ms={:.1}", count.get(), names_ms.get(), full_ms.get());
    std::thread::sleep(std::time::Duration::from_secs(3));

    // 2. Delete 20K files
    let d20 = base.join("20k");
    fs::create_dir_all(&d20).unwrap();
    let mut paths20 = Vec::with_capacity(20_000);
    for i in 0..20_000 {
        let p = d20.join(format!("del_{i:05}.txt"));
        fs::File::create(&p).unwrap();
        paths20.push(p);
    }
    let job20 = jobs::Job::new("del20k", jobs::Kind::Delete);
    let t0 = Instant::now();
    jobs::delete_forever(&job20, &paths20).unwrap();
    let del20_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("BENCH_DELETE_20K: ms={del20_ms:.1}");
    std::thread::sleep(std::time::Duration::from_secs(3));

    // 3. Delete 100K files
    let job100 = jobs::Job::new("del100k", jobs::Kind::Delete);
    let t0 = Instant::now();
    jobs::delete_forever(&job100, &paths100).unwrap();
    let del100_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("BENCH_DELETE_100K: ms={del100_ms:.1}");
    let _ = fs::remove_dir_all(&d100);
    let _ = fs::remove_dir_all(&d20);
    std::thread::sleep(std::time::Duration::from_secs(3));

    // 4. Find 1 file in 500K files (500 folders x 1,000 files)
    let d500 = base.join("500k");
    for d in 0..500 {
        let sub = d500.join(format!("dir_{d:04}"));
        fs::create_dir_all(&sub).unwrap();
        for f in 0..1000 {
            let name = if d == 499 && f == 999 { "ri_needle_500k_target.txt".to_string() } else { format!("item_{f:04}.txt") };
            fs::File::create(sub.join(name)).unwrap();
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let t0 = Instant::now();
    search::spawn(search::Query { root: d500.clone(), text: "ri_needle_500k_target".into(), content: false, regex: false, hidden: false, max: 100, category: String::new(), recursive: true }, Arc::new(AtomicBool::new(false)), tx, Arc::new(|| {}));
    let (mut found500, mut scanned500) = (0usize, 0usize);
    loop {
        match rx.recv().unwrap() {
            search::Msg::Batch(b) => found500 += b.len(),
            search::Msg::Done { scanned } => { scanned500 = scanned; break; }
        }
    }
    let find500_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("BENCH_FIND_500K: found={found500} scanned={scanned500} ms={find500_ms:.1}");
    std::thread::sleep(std::time::Duration::from_secs(3));

    // 5. Find 1 file in 1,000,000 files (reuse 500k + add 500 more folders x 1,000 files)
    for d in 500..1000 {
        let sub = d500.join(format!("dir_{d:04}"));
        fs::create_dir_all(&sub).unwrap();
        for f in 0..1000 {
            let name = if d == 999 && f == 999 { "ri_needle_1m_target.txt".to_string() } else { format!("item_{f:04}.txt") };
            fs::File::create(sub.join(name)).unwrap();
        }
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let t0 = Instant::now();
    search::spawn(search::Query { root: d500.clone(), text: "ri_needle_1m_target".into(), content: false, regex: false, hidden: false, max: 100, category: String::new(), recursive: true }, Arc::new(AtomicBool::new(false)), tx, Arc::new(|| {}));
    let (mut found1m, mut scanned1m) = (0usize, 0usize);
    loop {
        match rx.recv().unwrap() {
            search::Msg::Batch(b) => found1m += b.len(),
            search::Msg::Done { scanned } => { scanned1m = scanned; break; }
        }
    }
    let find1m_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!("BENCH_FIND_1M: found={found1m} scanned={scanned1m} ms={find1m_ms:.1}");

    let _ = fs::remove_dir_all(&base);
}
