# What changed

## 1.1.0 (not released yet)

Scripts and AI agents can now make voice-overs with Hummingbird.

- `--file` reads a text file of any length into a WAV file
- `--sentence-pause` and `--paragraph-pause` set the usual pauses
- `--help` and `--voices` explain the program, and there is a
  [guide for agents](https://github.com/adamwang99/hummingbird/blob/main/docs/AGENT-GUIDE.md)
- The answer tells the full path and the length of the sound
- Mistakes are explained in the console; text that is not English gets a warning
- The name of the sound file must now end in `.wav`

## 1.0.0 (2026-12-24)

The first release. Natural English speech in one 9.5 MB file, free forever and
100% on your PC.

- Five voices, each also as a whisper, and speed from 0.5× to 2×
- Texts of any length, read from the start or from the cursor
- Exact pauses with `[pause 2s]`
- Saves WAV files
- Updates itself without touching your text and settings

Download `Hummingbird.exe` and open it: there is nothing to install. It runs on
64-bit Windows 10 and 11. Windows may show a warning at the first start, because
the file has no paid publisher certificate.
