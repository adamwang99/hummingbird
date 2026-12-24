//! Settings and the last text, kept in `%APPDATA%\Hummingbird`.

use crate::engine::{Style, Voice, MAX_SPEED, MIN_SPEED};
use crate::text::Pauses;
use crate::VERSION;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The longest usual pause that can be set, in milliseconds.
pub const MAX_USUAL_PAUSE: u32 = 3_000;
const SETTINGS_FILE: &str = "settings.txt";
const TEXT_FILE: &str = "text.txt";
const BACKUP_FOLDER: &str = "backup";
const FIRST_TEXT: &str =
    "Hello! I am Hummingbird. Type or paste some English text here, and I will read it aloud.";

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub voice: Voice,
    pub style: Style,
    pub pauses: Pauses,
    pub auto_update: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            voice: Voice::default(),
            style: Style::default(),
            pauses: Pauses::default(),
            auto_update: true,
        }
    }
}

impl Settings {
    /// Unknown or damaged lines are ignored, so any version can read any file.
    fn parse(text: &str) -> Self {
        let mut s = Self::default();
        let pause = |v: &str| v.parse().map(|ms: u32| ms.min(MAX_USUAL_PAUSE));
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match (key.trim(), value.trim()) {
                ("voice", v) => s.voice = Voice::from_key(v).unwrap_or_default(),
                ("whisper", v) => s.style.whisper = v == "1",
                ("speed", v) => {
                    if let Ok(speed) = v.parse::<f32>() {
                        if speed.is_finite() {
                            s.style.speed = speed.clamp(MIN_SPEED, MAX_SPEED);
                        }
                    }
                }
                ("sentence_pause", v) => s.pauses.sentence = pause(v).unwrap_or(200),
                ("paragraph_pause", v) => s.pauses.paragraph = pause(v).unwrap_or(500),
                ("auto_update", v) => s.auto_update = v != "0",
                _ => {}
            }
        }
        s
    }

    fn format(&self) -> String {
        format!(
            "version={VERSION}\nvoice={}\nwhisper={}\nspeed={:.1}\nsentence_pause={}\nparagraph_pause={}\n\
             auto_update={}\n",
            self.voice.key(),
            self.style.whisper as u8,
            self.style.speed,
            self.pauses.sentence,
            self.pauses.paragraph,
            self.auto_update as u8
        )
    }
}

/// The folder that holds the settings. `HUMMINGBIRD_DATA` overrides it for tests.
pub fn folder() -> PathBuf {
    if let Some(dir) = std::env::var_os("HUMMINGBIRD_DATA") {
        return dir.into();
    }
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Hummingbird")
}

/// Reads the settings and the last text. An error means that they are there but
/// cannot be read now: going on would replace them.
pub fn load(folder: &Path) -> io::Result<(Settings, String)> {
    let settings = read(&folder.join(SETTINGS_FILE))?;
    let text = read(&folder.join(TEXT_FILE))?;
    if let Some(settings) = &settings {
        let version = settings.lines().find_map(|l| l.strip_prefix("version="));
        if version.map(str::trim) != Some(VERSION) {
            back_up(folder)?;
        }
    }
    Ok((
        settings.map_or_else(Settings::default, |s| Settings::parse(&s)),
        text.unwrap_or_else(|| FIRST_TEXT.to_string()),
    ))
}

/// The first start of another version keeps a copy of everything as it was.
fn back_up(folder: &Path) -> io::Result<()> {
    let backup = folder.join(BACKUP_FOLDER);
    fs::create_dir_all(&backup)?;
    for name in [SETTINGS_FILE, TEXT_FILE] {
        match fs::copy(folder.join(name), backup.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// `None` when there is no such file. Virus scanners hold files for a moment,
/// most of all after an update, so other errors get some more tries.
fn read(path: &Path) -> io::Result<Option<String>> {
    let mut tries = 0;
    loop {
        match fs::read(path) {
            Ok(bytes) => return Ok(Some(String::from_utf8_lossy(&bytes).into_owned())),
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) if tries == 20 => return Err(e),
            Err(_) => tries += 1,
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

pub fn save(folder: &Path, settings: &Settings, text: &str) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    replace(&folder.join(SETTINGS_FILE), settings.format().as_bytes())?;
    replace(&folder.join(TEXT_FILE), text.as_bytes())
}

/// Writes a new file and then swaps it in, so a crash never leaves half a file.
fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, bytes)?;
    fs::rename(&temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_settings_and_text_come_back() {
        let dir = std::env::temp_dir().join(format!("hummingbird-test-{}", std::process::id()));
        let first = (Settings::default(), FIRST_TEXT.to_string());
        assert_eq!(load(&dir).unwrap(), first);
        let settings = Settings {
            voice: Voice::Heart,
            style: Style {
                whisper: true,
                speed: 1.3,
            },
            pauses: Pauses {
                sentence: 0,
                paragraph: 1200,
            },
            auto_update: false,
        };
        save(&dir, &settings, "Line one\r\nLine “two”").unwrap();
        let expected = (settings, "Line one\r\nLine “two”".to_string());
        assert_eq!(load(&dir).unwrap(), expected);
        assert!(!dir.join(BACKUP_FOLDER).exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn another_version_keeps_a_copy_and_unreadable_files_stop_it() {
        let dir = std::env::temp_dir().join(format!("hummingbird-old-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let old = "version=0.0.1\nvoice=heart\n";
        fs::write(dir.join(SETTINGS_FILE), old).unwrap();
        fs::write(dir.join(TEXT_FILE), "My text").unwrap();
        let (settings, text) = load(&dir).unwrap();
        assert_eq!((settings.voice, text.as_str()), (Voice::Heart, "My text"));
        save(&dir, &settings, "Newer text").unwrap();
        load(&dir).unwrap();
        let backup = |name| fs::read_to_string(dir.join(BACKUP_FOLDER).join(name)).unwrap();
        assert_eq!((backup(SETTINGS_FILE), backup(TEXT_FILE)), (old.into(), "My text".into()));
        // A folder in place of the file: there, but not readable.
        fs::remove_file(dir.join(TEXT_FILE)).unwrap();
        fs::create_dir(dir.join(TEXT_FILE)).unwrap();
        assert!(load(&dir).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn damaged_settings_fall_back() {
        let s = Settings::parse("speed=NaN\nvoice=nobody\nrubbish\nspeed=99\nfuture=1");
        assert_eq!(s.voice, Voice::default());
        for voice in Voice::ALL {
            let line = format!("voice={}", voice.key());
            assert_eq!(Settings::parse(&line).voice, voice);
        }
        assert_eq!(s.style.speed, MAX_SPEED);
        assert_eq!(Settings::parse("speed=abc").style.speed, 1.0);
    }
}
