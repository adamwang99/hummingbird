#![windows_subsystem = "windows"]

use hummingbird::engine::{Engine, Style, Voice, MAX_SPEED, MIN_SPEED};
use hummingbird::text::Pauses;
use hummingbird::{ui, wav};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    let result = if args.is_empty() {
        ui::run().inspect_err(|e| ui::show_error(e))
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

/// NAME is one of [`Voice::key`].
///
/// `--say TEXT --out FILE [--voice NAME] [--whisper] [--speed N]`
fn say(args: &[String]) -> Result<(), String> {
    let mut text = None;
    let mut out = None;
    let mut voice = Voice::default();
    let mut style = Style::default();
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--say" => text = Some(value()?),
            "--out" => out = Some(PathBuf::from(value()?)),
            "--voice" => {
                let name = value()?;
                voice = Voice::from_key(name).ok_or(format!("unknown voice {name}"))?;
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
    let failed = |e: std::io::Error| format!("cannot save {}: {e}", out.display());
    let mut file = wav::Writer::create(&out).map_err(failed)?;
    let mut problem = None;
    Engine::new(style)?.speak(text, voice, Pauses::default(), &mut |samples| {
        problem = file.push(&wav::to_pcm16(samples)).err();
        problem.is_none()
    })?;
    if let Some(e) = problem {
        return Err(failed(e));
    }
    if file.seconds() == 0.0 {
        return Err("there is nothing to read".into());
    }
    file.finish().map(|_| ()).map_err(failed)
}
