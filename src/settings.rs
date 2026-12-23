//! Settings and the last text, kept in `%APPDATA%\Hummingbird`.

use crate::engine::{Style, Voice, MAX_SPEED, MIN_SPEED};
use crate::text::Pauses;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The longest usual pause that can be set, in milliseconds.
pub const MAX_USUAL_PAUSE: u32 = 3_000;
const SETTINGS_FILE: &str = "settings.txt";
const TEXT_FILE: &str = "text.txt";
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
            "voice={}\nwhisper={}\nspeed={:.1}\nsentence_pause={}\nparagraph_pause={}\n\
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

pub fn load(folder: &Path) -> (Settings, String) {
    let settings = fs::read(folder.join(SETTINGS_FILE))
        .map(|b| Settings::parse(&String::from_utf8_lossy(&b)))
        .unwrap_or_default();
    let text = fs::read(folder.join(TEXT_FILE))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_else(|_| FIRST_TEXT.to_string());
    (settings, text)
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
        assert_eq!(load(&dir), (Settings::default(), FIRST_TEXT.to_string()));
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
        assert_eq!(load(&dir), (settings, "Line one\r\nLine “two”".to_string()));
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
