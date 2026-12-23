//! The thread that makes sound, so that the window never waits.

use super::{post, WM_WORKER};
use crate::engine::{Engine, Style, Voice, SAMPLE_RATE};
use crate::player::Player;
use crate::wav;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use windows_sys::Win32::Foundation::HWND;

pub enum Job {
    Speak {
        text: String,
        voice: Voice,
        style: Style,
    },
    Save {
        text: String,
        voice: Voice,
        style: Style,
        path: PathBuf,
    },
}

pub enum News {
    /// Seconds of sound made so far for a file.
    Progress(f32),
    Spoken,
    Saved(PathBuf, f32),
    /// The text had nothing to read.
    Nothing,
    Failed(String),
}

pub struct Event {
    pub job: u32,
    pub news: News,
}

pub struct Worker {
    jobs: Sender<(u32, Job)>,
    /// The number of the job that may run. Changing it stops the present one.
    current: Arc<AtomicU32>,
}

impl Worker {
    /// Starts the thread, which loads the voice at once.
    pub fn start(window: HWND, style: Style) -> Self {
        let (jobs, inbox) = channel::<(u32, Job)>();
        let current = Arc::new(AtomicU32::new(0));
        let latest = current.clone();
        let window = window as isize;
        std::thread::spawn(move || {
            let mut engine = Engine::new(style);
            for (number, job) in inbox {
                let stopped = || latest.load(Ordering::Relaxed) != number;
                if stopped() {
                    continue;
                }
                let news = match &mut engine {
                    Ok(engine) => run(engine, job, &stopped, &|seconds| {
                        let news = News::Progress(seconds);
                        post(window, WM_WORKER, Event { job: number, news });
                    })
                    .unwrap_or_else(News::Failed),
                    Err(e) => News::Failed(e.clone()),
                };
                post(window, WM_WORKER, Event { job: number, news });
            }
        });
        Self { jobs, current }
    }

    pub fn send(&self, job: Job) {
        let number = self.current.fetch_add(1, Ordering::Relaxed) + 1;
        // The thread only ends together with the program.
        let _ = self.jobs.send((number, job));
    }

    pub fn stop(&self) {
        self.current.fetch_add(1, Ordering::Relaxed);
    }

    pub fn is_current(&self, job: u32) -> bool {
        self.current.load(Ordering::Relaxed) == job
    }
}

fn run(
    engine: &mut Engine,
    job: Job,
    stopped: &dyn Fn() -> bool,
    progress: &dyn Fn(f32),
) -> Result<News, String> {
    match job {
        Job::Speak { text, voice, style } => {
            engine.set_style(style)?;
            let mut player = Player::open().map_err(|_| "không mở được loa".to_string())?;
            let mut any = false;
            engine.speak(&text, voice, &mut |samples| {
                any = true;
                player.push(wav::to_pcm16(samples), stopped)
            })?;
            player.finish(stopped);
            Ok(if any { News::Spoken } else { News::Nothing })
        }
        Job::Save {
            text,
            voice,
            style,
            path,
        } => {
            engine.set_style(style)?;
            let mut pcm: Vec<i16> = Vec::new();
            let mut told = 0;
            engine.speak(&text, voice, &mut |samples| {
                pcm.extend(wav::to_pcm16(samples));
                if pcm.len() - told > 10 * SAMPLE_RATE as usize {
                    told = pcm.len();
                    progress(seconds(told));
                }
                !stopped()
            })?;
            if stopped() || pcm.is_empty() {
                return Ok(News::Nothing);
            }
            wav::save(&path, &pcm).map_err(|e| format!("không ghi được tệp ({e})"))?;
            Ok(News::Saved(path, seconds(pcm.len())))
        }
    }
}

fn seconds(samples: usize) -> f32 {
    samples as f32 / SAMPLE_RATE as f32
}
