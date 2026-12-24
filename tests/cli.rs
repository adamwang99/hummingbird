//! The program as scripts and agents use it: the real exe, never its window.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A folder of its own, with a space and a letter outside ASCII in the name.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("hummingbird é {name} {}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn hummingbird(folder: &Path, args: &[&str]) -> Output {
    assert!(!args.is_empty(), "that would open the window");
    Command::new(env!("CARGO_BIN_EXE_Hummingbird"))
        .args(args)
        .current_dir(folder)
        .output()
        .unwrap()
}

/// Reads and returns the seconds it tells, checked against the file.
fn seconds(folder: &Path, args: &[&str]) -> f32 {
    let done = hummingbird(folder, &[args, &["--out", "a.wav"]].concat());
    let answer = String::from_utf8(done.stdout).unwrap();
    assert!(done.status.success() && done.stderr.is_empty(), "{answer}");
    let wav = folder.join("a.wav");
    let told = answer
        .strip_prefix(&format!("file: {}\nseconds: ", wav.display()))
        .unwrap_or_else(|| panic!("{answer}"));
    let told: f32 = told.trim_end().parse().unwrap();
    let real = (fs::read(&wav).unwrap().len() - 44) as f32 / 48_000.0;
    assert!((told - real).abs() < 0.002, "{told} {real}");
    told
}

#[test]
fn file_reads_like_text_and_pauses_count() {
    let folder = folder("read");
    fs::write(folder.join("script.txt"), "\u{feff}One bird.\r\n\r\nTwo birds. Three.").unwrap();
    let from_text = seconds(&folder, &["--say", "One bird.\n\nTwo birds. Three."]);
    let from_file = seconds(&folder, &["--file", "script.txt"]);
    assert_eq!(from_text, from_file);
    let quiet = ["--sentence-pause", "1.2", "--paragraph-pause", "2.5"];
    let longer = seconds(&folder, &[&["--file", "script.txt"], &quiet[..]].concat());
    // One second more after a sentence and two more after the paragraph.
    assert!((longer - from_file - 3.0).abs() < 0.002, "{from_file} {longer}");
    let foreign = hummingbird(&folder, &["--say", "Xin chào bạn.", "--out", "a.wav"]);
    assert!(foreign.status.success());
    assert!(String::from_utf8(foreign.stdout).unwrap().contains("\nwarning: "));
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_failure_is_told_and_leaves_the_old_file() {
    let folder = folder("fail");
    fs::write(folder.join("old.wav"), "old").unwrap();
    fs::write(folder.join("empty.txt"), " \r\n").unwrap();
    for (args, reason) in [
        (["--file", "missing.txt", "--out", "old.wav"], "cannot open missing.txt"),
        (["--file", "empty.txt", "--out", "old.wav"], "there is nothing to read"),
        (["--file", "old.wav", "--out", "no folder/a.wav"], "cannot save no folder/a.wav"),
        (["--say", "Hi.", "--out", "old.mp3"], "must end in .wav"),
    ] {
        let done = hummingbird(&folder, &args);
        let error = String::from_utf8(done.stderr).unwrap();
        assert_eq!(done.status.code(), Some(1), "{args:?}");
        assert!(done.stdout.is_empty() && error.contains(reason), "{args:?}: {error}");
    }
    assert_eq!(fs::read(folder.join("old.wav")).unwrap(), b"old");
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 2);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn it_explains_itself() {
    let folder = std::env::temp_dir();
    let voices = hummingbird(&folder, &["--voices"]);
    assert_eq!(voices.stdout, b"fenrir\nbella\nadam\nmichael\nheart\n");
    let help = String::from_utf8(hummingbird(&folder, &["--help"]).stdout).unwrap();
    assert!(help.starts_with(&format!("Hummingbird {}\n", env!("CARGO_PKG_VERSION"))));
    assert!(help.contains("--sentence-pause"));
}
