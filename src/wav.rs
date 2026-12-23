//! Sound samples to 16-bit PCM and WAV files.

use crate::engine::SAMPLE_RATE;
use std::fs::{self, File};
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub fn to_pcm16(samples: &[f32]) -> Vec<i16> {
    samples
        .iter()
        .map(|s| (s.clamp(-1.0, 1.0) * 32767.0).round() as i16)
        .collect()
}

/// The most bytes of sound a WAV file can hold: almost 25 hours.
const MAX_BYTES: u64 = u32::MAX as u64 - 36;

fn header(data_len: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(44);
    out.extend(b"RIFF");
    out.extend((36 + data_len).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes()); // PCM
    out.extend(1u16.to_le_bytes()); // mono
    out.extend(SAMPLE_RATE.to_le_bytes());
    out.extend((SAMPLE_RATE * 2).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(data_len.to_le_bytes());
    out
}

/// Writes a WAV file while the sound is being made, so that hours of sound need
/// no memory. The file gets its name only when it is complete.
pub struct Writer {
    file: Option<BufWriter<File>>,
    path: PathBuf,
    unfinished: PathBuf,
    samples: u64,
}

impl Writer {
    pub fn create(path: &Path) -> io::Result<Self> {
        let mut name = path.as_os_str().to_owned();
        name.push(".part");
        let unfinished = PathBuf::from(name);
        let mut file = BufWriter::new(File::create(&unfinished)?);
        file.write_all(&header(0))?;
        Ok(Self {
            file: Some(file),
            path: path.to_path_buf(),
            unfinished,
            samples: 0,
        })
    }

    pub fn push(&mut self, pcm: &[i16]) -> io::Result<()> {
        self.samples += pcm.len() as u64;
        if self.samples * 2 > MAX_BYTES {
            return Err(io::Error::other("a WAV file holds at most 24 hours"));
        }
        let file = self.file.as_mut().expect("open until finished");
        for s in pcm {
            file.write_all(&s.to_le_bytes())?;
        }
        Ok(())
    }

    pub fn seconds(&self) -> f32 {
        self.samples as f32 / SAMPLE_RATE as f32
    }

    /// Completes the file and returns its length in seconds.
    pub fn finish(mut self) -> io::Result<f32> {
        let mut file = self.file.take().expect("open until finished");
        file.seek(SeekFrom::Start(0))?;
        file.write_all(&header((self.samples * 2) as u32))?;
        file.flush()?;
        drop(file);
        fs::rename(&self.unfinished, &self.path)?;
        Ok(self.seconds())
    }
}

impl Drop for Writer {
    /// Leaves nothing behind when the work was stopped or failed.
    fn drop(&mut self) {
        self.file = None;
        let _ = fs::remove_file(&self.unfinished);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_is_complete_or_absent() {
        let path = std::env::temp_dir().join(format!("hummingbird-{}.wav", std::process::id()));
        let mut writer = Writer::create(&path).unwrap();
        writer.push(&to_pcm16(&[0.0, 1.0])).unwrap();
        writer.push(&to_pcm16(&[-2.0])).unwrap();
        assert!(!path.exists());
        writer.finish().unwrap();
        let wav = fs::read(&path).unwrap();
        assert_eq!(wav.len(), 50);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(wav[24..28], 24_000u32.to_le_bytes());
        assert_eq!(wav[40..44], 6u32.to_le_bytes());
        assert_eq!(wav[44..], [0, 0, 0xff, 0x7f, 0x01, 0x80]);

        // A second one that is stopped must not touch the first.
        let mut writer = Writer::create(&path).unwrap();
        writer.push(&[1; 100]).unwrap();
        let unfinished = writer.unfinished.clone();
        drop(writer);
        assert_eq!(fs::read(&path).unwrap(), wav);
        assert!(!unfinished.exists());
        fs::remove_file(&path).unwrap();
    }
}
