#![windows_subsystem = "windows"]

use hummingbird::engine::{Engine, Style, Voice, MAX_SPEED, MIN_SPEED};
use hummingbird::{ui, wav};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let result = if args.is_empty() {
        ui::run()
    } else {
        say(&args)
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// `--say TEXT --out FILE [--voice michael|heart] [--whisper] [--speed N]`
fn say(args: &[String]) -> Result<(), String> {
    let mut text = None;
    let mut out = None;
    let mut voice = Voice::Michael;
    let mut style = Style::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--say" => text = Some(value()?),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--voice" => {
                voice = match value()?.as_str() {
                    "michael" => Voice::Michael,
                    "heart" => Voice::Heart,
                    other => return Err(format!("unknown voice {other}")),
                }
            }
            "--whisper" => style.whisper = true,
            "--speed" => {
                style.speed = value()?
                    .parse()
                    .ok()
                    .filter(|s| (MIN_SPEED..=MAX_SPEED).contains(s))
                    .ok_or(format!("the speed must be {MIN_SPEED} to {MAX_SPEED}"))?;
            }
            other => return Err(format!("unknown option {other}")),
        }
    }
    let text = text.ok_or("--say TEXT is missing")?;
    let out = out.ok_or("--out FILE is missing")?;
    let sound = Engine::new(style)?.render(text, voice)?;
    if sound.is_empty() {
        return Err("there is nothing to read".into());
    }
    wav::save(&out, &wav::to_pcm16(&sound)).map_err(|e| format!("cannot save {}: {e}", out.display()))
}
