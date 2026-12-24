![Hummingbird: your words take flight](docs/images/banner.png)

# Hummingbird

**Natural English speech in one tiny file. Free forever, and 100% on your PC.**

Paste some text, press Read, and listen. No account, no cloud, no installer, no
graphics card.

![The window of Hummingbird](docs/images/window.png)

## Why Hummingbird

- **Tiny.** One 9.5 MB file holds the program, five voices and the speech engine.
- **Made for modest PCs.** It needs one CPU core and less than 50 MB of memory while
  reading.
- **Fast.** One core of a 2016 Xeon E5-2680 v4 makes speech about 35 times faster
  than it is spoken: an hour of sound in less than two minutes.
- **Private.** Your text never leaves your PC. The internet is only used to look
  for updates, and you can switch that off.
- **Free forever.** No trial, no subscription, no advertisements.

## What it does

- Five voices: Fenrir, Bella, Adam, Michael and Heart, each also as a whisper
- Speed from 0.5× to 2×
- Texts of any length; reading starts at once and goes on from the cursor
- Silence exactly where you want it: `[pause 2s]`
- Saves WAV files, for up to 24 hours of sound each
- Updates itself; your text and settings stay as they are

Hummingbird speaks English only.

## Start

1. Download `Hummingbird.exe` from
   [Releases](https://github.com/adamwang99/hummingbird/releases/latest).
2. Open it. That is all. It runs on 64-bit Windows 10 and 11.

Windows may show a warning at the first start, because the file has no paid
publisher certificate.

| Key | Does |
| --- | --- |
| Ctrl+Enter | Read from the start |
| Ctrl+Shift+Enter | Read from the cursor |
| Esc | Stop |

Your text and settings are in `%APPDATA%\Hummingbird`. The first start of a new
version puts a copy of them in the folder `backup` there.

## For scripts and AI agents

Hummingbird turns a text file into a WAV file without opening its window. This
needs version 1.1.0 or newer.

```powershell
.\Hummingbird.exe --file script.txt --out voice.wav --voice bella | Out-Host
```

It answers with the full path and the length of the sound. `--help` shows
everything, `--voices` lists the voices, and the
[guide for agents](docs/AGENT-GUIDE.md) is one page to give to your agent.

## Build it

With [Rust](https://rustup.rs) and the Visual Studio C++ build tools:

```
cargo build --release
cargo test --profile quick
```

## Contact

Made by Adam Wang (Adam Uses AI). *Learn with discernment · Work with purpose.*

- Website: [adamusesai.com](https://adamusesai.com)
- YouTube: [@adamdungai](https://www.youtube.com/@adamdungai)
- Email: [hello@adamusesai.com](mailto:hello@adamusesai.com)

## Licence and thanks

Apache-2.0, see [LICENSE](LICENSE). Hummingbird stands on the work of others:
[Chotu TTS](https://huggingface.co/KingNish) and
[Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) for the voices,
[uccharan](https://crates.io/crates/uccharan) for pronunciation and
[rten](https://github.com/robertknight/rten) for running the model. See
[NOTICE](NOTICE).
