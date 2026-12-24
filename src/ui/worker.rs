//! The thread that makes sound, so that the window never waits.

use super::{post, WM_WORKER};
use crate::engine::{Engine, Style, Voice};
use crate::player::Player;
use crate::text::{from_place, parts, Pauses};
use crate::wav;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Sender};
use std::sync::Arc;
use windows_sys::Win32::Foundation::HWND;

pub enum Job {
    Speak {
        text: String,
        voice: Voice,
        style: Style,
        pauses: Pauses,
        /// The character to begin at.
        from: usize,
    },
    Save {
        text: String,
        voice: Voice,
        style: Style,
        pauses: Pauses,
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
    /// Where in the text the sound that is being heard comes from.
    heard: Arc<AtomicUsize>,
}

/// No sound has been heard yet.
const NOWHERE: usize = usize::MAX;

impl Worker {
    /// Starts the thread, which loads the voice at once.
    pub fn start(window: HWND, style: Style) -> Self {
        let (jobs, inbox) = channel::<(u32, Job)>();
        let current = Arc::new(AtomicU32::new(0));
        let latest = current.clone();
        let heard = Arc::new(AtomicUsize::new(NOWHERE));
        let place = heard.clone();
        let window = window as isize;
        std::thread::spawn(move || {
            let mut engine = Engine::new(style);
            for (number, job) in inbox {
                let stopped = || latest.load(Ordering::Relaxed) != number;
                if stopped() {
                    continue;
                }
                let news = match &mut engine {
                    Ok(engine) => run(engine, job, &place, &stopped, &|seconds| {
                        let news = News::Progress(seconds);
                        post(window, WM_WORKER, Event { job: number, news });
                    })
                    .unwrap_or_else(News::Failed),
                    Err(e) => News::Failed(e.clone()),
                };
                post(window, WM_WORKER, Event { job: number, news });
            }
        });
        Self {
            jobs,
            current,
            heard,
        }
    }

    /// The start of the sentence or pause that is being heard, in characters.
    pub fn heard(&self) -> Option<usize> {
        Some(self.heard.load(Ordering::Relaxed)).filter(|p| *p != NOWHERE)
    }

    pub fn send(&self, job: Job) {
        self.heard.store(NOWHERE, Ordering::Relaxed);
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
    heard: &Arc<AtomicUsize>,
    stopped: &dyn Fn() -> bool,
    progress: &dyn Fn(f32),
) -> Result<News, String> {
    match job {
        Job::Speak {
            text,
            voice,
            style,
            pauses,
            from,
        } => {
            engine.set_style(style)?;
            let mut player = Player::open(heard.clone()).map_err(|_| "no speakers could be opened".to_string())?;
            let mut any = false;
            let parts = from_place(parts(&text, pauses), from);
            engine.speak_parts(&parts, voice, &mut |part, samples| {
                any = true;
                player.push(wav::to_pcm16(samples), part.start, stopped)
            })?;
            player.finish(stopped);
            Ok(if any { News::Spoken } else { News::Nothing })
        }
        Job::Save {
            text,
            voice,
            style,
            pauses,
            path,
        } => {
            engine.set_style(style)?;
            let failed = |e: std::io::Error| format!("the file could not be written ({e})");
            let mut file = wav::Writer::create(&path).map_err(failed)?;
            let mut told = 0.0;
            let mut problem = None;
            engine.speak(&text, voice, pauses, &mut |samples| {
                problem = file.push(&wav::to_pcm16(samples)).err();
                if file.seconds() - told > 10.0 {
                    told = file.seconds();
                    progress(told);
                }
                problem.is_none() && !stopped()
            })?;
            if let Some(e) = problem {
                return Err(failed(e));
            }
            // Dropping the unfinished file removes it.
            if stopped() || file.seconds() == 0.0 {
                return Ok(News::Nothing);
            }
            let seconds = file.finish().map_err(failed)?;
            Ok(News::Saved(path, seconds))
        }
    }
}
