//! The program without its window, for scripts and agents.

use crate::engine::{Engine, Style, Voice, MAX_SPEED, MIN_SPEED};
use crate::settings::MAX_USUAL_PAUSE;
use crate::text::{looks_foreign, Pauses};
use crate::{wav, VERSION};
use std::fs::{self, OpenOptions};
use std::io;
use std::os::windows::io::IntoRawHandle;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Storage::FileSystem::{GetFileType, FILE_TYPE_UNKNOWN};
use windows_sys::Win32::System::Console::{
    AttachConsole, GetStdHandle, SetStdHandle, ATTACH_PARENT_PROCESS, STD_ERROR_HANDLE,
    STD_OUTPUT_HANDLE,
};

const HELP: &str = "\
Reads English text aloud into a WAV file. Offline, no window, no sound.

  Hummingbird.exe --say TEXT  --out FILE.wav [options]
  Hummingbird.exe --file FILE --out FILE.wav [options]

  --say TEXT            the text itself
  --file FILE           a text file of any length, in UTF-8 or UTF-16
  --out FILE.wav        where the sound goes; replaces a file that is there
  --voice NAME          see --voices; default fenrir
  --whisper             whisper instead of speaking
  --speed N             0.5 to 2, default 1
  --sentence-pause S    silence after a sentence, 0 to 3 seconds, default 0.2
  --paragraph-pause S   silence after a paragraph, 0 to 3 seconds, default 0.5
  --voices              list the voices, one name per line
  --help                show this

Write [pause 2s] in the text for exactly two seconds of silence, up to 60.

When it worked, the exit code is 0 and two lines are printed:
  file: C:\\full\\path\\FILE.wav
  seconds: 12.345
Otherwise the exit code is 1, the reason is on the error output and FILE.wav
is left as it was.

A third line, \"warning: ...\", comes when some of the text is not English.

PowerShell only waits for this program if its output goes through a pipe:
  .\\Hummingbird.exe --say \"Hi.\" --out hi.wav | Out-Host

Guide for agents:
https://github.com/adamwang99/hummingbird/blob/main/docs/AGENT-GUIDE.md";

#[derive(Debug, PartialEq)]
enum Job {
    Help,
    Voices,
    Read(Request),
}

#[derive(Debug, PartialEq)]
enum Source {
    Text(String),
    File(PathBuf),
}

#[derive(Debug, PartialEq)]
struct Request {
    source: Source,
    out: PathBuf,
    voice: Voice,
    style: Style,
    pauses: Pauses,
}

/// Does what the command line asks for and returns what to print.
pub fn run(args: &[String]) -> Result<String, String> {
    match parse(args)? {
        Job::Help => Ok(format!("Hummingbird {VERSION}\n{HELP}")),
        Job::Voices => Ok(Voice::ALL.map(Voice::key).join("\n")),
        Job::Read(request) => read(&request),
    }
}

fn parse(args: &[String]) -> Result<Job, String> {
    let mut source = None;
    let mut out = None;
    let mut voice = Voice::default();
    let mut style = Style::default();
    let mut pauses = Pauses::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--help" | "-h" | "/?" => return Ok(Job::Help),
            "--voices" => return Ok(Job::Voices),
            "--say" | "--file" => {
                let value = value()?;
                let new = match arg.as_str() {
                    "--say" => Source::Text(value.clone()),
                    _ => Source::File(value.into()),
                };
                if source.replace(new).is_some() {
                    return Err("give the text once: either --say or --file".into());
                }
            }
            "--out" => out = Some(PathBuf::from(value()?)),
            "--voice" => {
                let name = value()?;
                voice = Voice::from_key(name).ok_or_else(|| {
                    let all = Voice::ALL.map(Voice::key).join(", ");
                    format!("unknown voice {name}: choose from {all}")
                })?;
            }
            "--whisper" => style.whisper = true,
            "--speed" => style.speed = number(arg, value()?, MIN_SPEED, MAX_SPEED)?,
            "--sentence-pause" => pauses.sentence = pause(arg, value()?)?,
            "--paragraph-pause" => pauses.paragraph = pause(arg, value()?)?,
            other => return Err(format!("unknown option {other}: see --help")),
        }
    }
    let source = source.ok_or("the text is missing: give --say TEXT or --file FILE")?;
    let out = out.ok_or("--out FILE.wav is missing")?;
    // Nobody shall get WAV sound in a file called .mp3, or lose the text file.
    if !out.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
        return Err(format!("{}: the name must end in .wav", out.display()));
    }
    Ok(Job::Read(Request {
        source,
        out,
        voice,
        style,
        pauses,
    }))
}

fn number(option: &str, value: &str, min: f32, max: f32) -> Result<f32, String> {
    value
        .parse()
        .ok()
        .filter(|n| (min..=max).contains(n))
        .ok_or(format!("{option} must be {min} to {max}, not {value}"))
}

/// Seconds on the command line, milliseconds inside.
fn pause(option: &str, value: &str) -> Result<u32, String> {
    let seconds = number(option, value, 0.0, MAX_USUAL_PAUSE as f32 / 1000.0)?;
    Ok((seconds * 1000.0).round() as u32)
}

fn read(request: &Request) -> Result<String, String> {
    let text = match &request.source {
        Source::Text(text) => text.clone(),
        Source::File(path) => load(path)?,
    };
    let failed = |e: io::Error| format!("cannot save {}: {e}", request.out.display());
    let out = std::path::absolute(&request.out).map_err(failed)?;
    let engine = Engine::new(request.style)?;
    let mut file = wav::Writer::create(&out).map_err(failed)?;
    let mut problem = None;
    engine.speak(&text, request.voice, request.pauses, &mut |samples| {
        problem = file.push(&wav::to_pcm16(samples)).err();
        problem.is_none()
    })?;
    if let Some(e) = problem {
        return Err(failed(e));
    }
    if file.seconds() == 0.0 {
        return Err("there is nothing to read".into());
    }
    let seconds = file.finish().map_err(failed)?;
    let mut answer = format!("file: {}\nseconds: {seconds:.3}", out.display());
    if looks_foreign(&text) {
        answer += "\nwarning: some of the text is not English, the only language of this program";
    }
    Ok(answer)
}

fn load(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("cannot open {}: {e}", path.display()))?;
    decode(&bytes).ok_or(format!(
        "{} is not a text file in UTF-8 or UTF-16",
        path.display()
    ))
}

/// UTF-8, or UTF-16 with its mark, which is what `>` writes in Windows PowerShell.
fn decode(bytes: &[u8]) -> Option<String> {
    let wide = |bytes: &[u8], join: fn([u8; 2]) -> u16| {
        let units = bytes.chunks(2).map(|b| b.try_into().map(join));
        String::from_utf16(&units.collect::<Result<Vec<_>, _>>().ok()?).ok()
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => wide(rest, u16::from_be_bytes),
        [0xef, 0xbb, 0xbf, rest @ ..] => String::from_utf8(rest.to_vec()).ok(),
        _ => String::from_utf8(bytes.to_vec()).ok(),
    }
}

/// Lets a program with a window print to the console it was started from.
/// Output that already goes to a file or another program is left alone.
pub fn use_console() {
    // SAFETY: plain calls; the console handles stay open until the program ends.
    unsafe {
        let missing = [STD_OUTPUT_HANDLE, STD_ERROR_HANDLE]
            .map(|which| (which, GetFileType(GetStdHandle(which)) == FILE_TYPE_UNKNOWN));
        if !missing.iter().any(|m| m.1) || AttachConsole(ATTACH_PARENT_PROCESS) == 0 {
            return;
        }
        for (which, _) in missing.into_iter().filter(|m| m.1) {
            if let Ok(console) = OpenOptions::new().read(true).write(true).open("CONOUT$") {
                SetStdHandle(which, console.into_raw_handle());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &str) -> Result<Job, String> {
        parse(&line.split(' ').map(String::from).collect::<Vec<_>>())
    }

    #[test]
    fn options_are_understood() {
        let all = "--file a.txt --out b.WAV --voice bella --whisper --speed 1.5 \
                   --sentence-pause 0.35 --paragraph-pause 3";
        let request = Request {
            source: Source::File("a.txt".into()),
            out: "b.WAV".into(),
            voice: Voice::Bella,
            style: Style {
                whisper: true,
                speed: 1.5,
            },
            pauses: Pauses {
                sentence: 350,
                paragraph: 3000,
            },
        };
        assert_eq!(parsed(all), Ok(Job::Read(request)));
        assert_eq!(parsed("--say hi --help"), Ok(Job::Help));
        assert_eq!(parsed("--voices"), Ok(Job::Voices));
    }

    #[test]
    fn mistakes_are_explained() {
        for (line, reason) in [
            ("--out a.wav", "the text is missing"),
            ("--say hi", "--out FILE.wav is missing"),
            ("--say hi --out", "--out needs a value"),
            ("--say hi --file a.txt --out a.wav", "give the text once"),
            ("--file a.txt --out a.txt", "must end in .wav"),
            ("--say hi --out a.mp3", "must end in .wav"),
            ("--say hi --out a.wav --voice bob", "fenrir, bella, adam, michael, heart"),
            ("--say hi --out a.wav --speed 9", "0.5 to 2, not 9"),
            ("--say hi --out a.wav --speed NaN", "0.5 to 2, not NaN"),
            ("--say hi --out a.wav --sentence-pause -1", "0 to 3, not -1"),
            ("--say hi --out a.wav --loud", "unknown option --loud"),
        ] {
            let error = parsed(line).unwrap_err();
            assert!(error.contains(reason), "{line}: {error}");
        }
    }

    #[test]
    fn help_tells_the_true_limits() {
        let pauses = Pauses::default();
        for fact in [
            format!("default {}\n", Voice::default().key()),
            format!("{MIN_SPEED} to {MAX_SPEED}, default 1\n"),
            format!("default {}\n", pauses.sentence as f32 / 1000.0),
            format!("default {}\n", pauses.paragraph as f32 / 1000.0),
            format!("0 to {} seconds", MAX_USUAL_PAUSE / 1000),
        ] {
            assert!(HELP.contains(&fact), "{fact}");
        }
    }

    #[test]
    fn text_files_are_decoded() {
        let text = "“Hi” é";
        let units = || text.encode_utf16();
        let with = |mark: &[u8], rest: Vec<u8>| [mark, &rest].concat();
        for bytes in [
            text.as_bytes().to_vec(),
            with(&[0xef, 0xbb, 0xbf], text.into()),
            with(&[0xff, 0xfe], units().flat_map(u16::to_le_bytes).collect()),
            with(&[0xfe, 0xff], units().flat_map(u16::to_be_bytes).collect()),
        ] {
            assert_eq!(decode(&bytes).as_deref(), Some(text));
        }
        assert_eq!(decode(b"\x93old Windows text\x94"), None);
        assert_eq!(decode(b"\xff\xfeodd"), None);
    }
}
