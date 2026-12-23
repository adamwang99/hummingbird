//! Sound samples to 16-bit PCM and WAV files.

use crate::engine::SAMPLE_RATE;
use std::io::{self, Write};
use std::path::Path;

pub fn to_pcm16(samples: &[f32]) -> Vec<i16> {
    samples
        .iter()
        .map(|s| (s.clamp(-1.0, 1.0) * 32767.0).round() as i16)
        .collect()
}

pub fn encode(pcm: &[i16]) -> Vec<u8> {
    let data_len = (pcm.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + pcm.len() * 2);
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
    for s in pcm {
        out.extend(s.to_le_bytes());
    }
    out
}

pub fn save(path: &Path, pcm: &[i16]) -> io::Result<()> {
    std::fs::File::create(path)?.write_all(&encode(pcm))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_clipping() {
        let pcm = to_pcm16(&[0.0, 1.0, -2.0]);
        assert_eq!(pcm, [0, 32767, -32767]);
        let wav = encode(&pcm);
        assert_eq!(wav.len(), 50);
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(wav[24..28], 24_000u32.to_le_bytes());
        assert_eq!(wav[40..44], 6u32.to_le_bytes());
    }
}
