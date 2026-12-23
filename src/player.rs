//! Plays sound through waveOut while more of it is still being made.

use crate::engine::SAMPLE_RATE;
use std::collections::VecDeque;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::Media::Audio::{
    waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader,
    waveOutWrite, CALLBACK_EVENT, HWAVEOUT, WAVEFORMATEX, WAVEHDR, WAVE_FORMAT_PCM, WAVE_MAPPER,
    WAVERR_STILLPLAYING,
};
use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

/// Sound waiting to be played beyond this makes `push` wait: 20 seconds.
const MAX_QUEUED: usize = 20 * SAMPLE_RATE as usize;
const HEADER_SIZE: u32 = std::mem::size_of::<WAVEHDR>() as u32;

struct Block {
    header: Box<WAVEHDR>,
    // Owns the memory that `header` points to.
    samples: Vec<i16>,
    place: usize,
}

pub struct Player {
    device: HWAVEOUT,
    event: HANDLE,
    blocks: VecDeque<Block>,
    queued: usize,
    silent: bool,
    heard: Arc<AtomicUsize>,
}

impl Player {
    /// `heard` always gets the place of the sound that is being heard.
    pub fn open(heard: Arc<AtomicUsize>) -> Result<Self, String> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut device = null_mut();
        // SAFETY: `format` and `device` live through the calls; the event is
        // closed only after the device.
        unsafe {
            let event = CreateEventW(null_mut(), 0, 0, null_mut());
            let code = waveOutOpen(
                &mut device,
                WAVE_MAPPER,
                &format,
                event as usize,
                0,
                CALLBACK_EVENT,
            );
            if code != 0 {
                CloseHandle(event);
                return Err(format!("waveOutOpen failed with code {code}"));
            }
            Ok(Self {
                device,
                event,
                blocks: VecDeque::new(),
                queued: 0,
                // For tests: everything runs, but nothing is heard.
                silent: std::env::var_os("HUMMINGBIRD_SILENT").is_some(),
                heard,
            })
        }
    }

    /// Adds sound to the end; `place` says where in the text it comes from.
    /// Returns false when `stopped` became true.
    pub fn push(
        &mut self,
        mut samples: Vec<i16>,
        place: usize,
        stopped: &dyn Fn() -> bool,
    ) -> bool {
        if samples.is_empty() {
            return !stopped();
        }
        if self.silent {
            samples.fill(0);
        }
        // SAFETY: WAVEHDR is plain data. The box and the samples stay in place
        // in `blocks` until the device has finished with them.
        unsafe {
            let mut header: Box<WAVEHDR> = Box::new(std::mem::zeroed());
            header.lpData = samples.as_mut_ptr().cast();
            header.dwBufferLength = (samples.len() * 2) as u32;
            waveOutPrepareHeader(self.device, &mut *header, HEADER_SIZE);
            if waveOutWrite(self.device, &mut *header, HEADER_SIZE) != 0 {
                waveOutUnprepareHeader(self.device, &mut *header, HEADER_SIZE);
                return false;
            }
            self.queued += samples.len();
            self.blocks.push_back(Block {
                header,
                samples,
                place,
            });
        }
        self.wait_until(MAX_QUEUED, stopped)
    }

    /// Waits for the end of the sound. Returns false when it was stopped.
    pub fn finish(&mut self, stopped: &dyn Fn() -> bool) -> bool {
        self.wait_until(0, stopped)
    }

    fn wait_until(&mut self, limit: usize, stopped: &dyn Fn() -> bool) -> bool {
        loop {
            self.free_finished();
            if stopped() {
                return false;
            }
            if self.queued <= limit {
                return true;
            }
            // SAFETY: the event lives as long as `self`.
            unsafe { WaitForSingleObject(self.event, 30) };
        }
    }

    fn free_finished(&mut self) {
        while let Some(front) = self.blocks.front_mut() {
            // SAFETY: the header was prepared by this device.
            let code =
                unsafe { waveOutUnprepareHeader(self.device, &mut *front.header, HEADER_SIZE) };
            if code == WAVERR_STILLPLAYING {
                break;
            }
            self.queued -= front.samples.len();
            self.blocks.pop_front();
        }
        if let Some(playing) = self.blocks.front() {
            self.heard.store(playing.place, Ordering::Relaxed);
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        // SAFETY: the reset marks every block as done, so all memory can go.
        unsafe {
            waveOutReset(self.device);
            self.free_finished();
            waveOutClose(self.device);
            CloseHandle(self.event);
        }
    }
}
