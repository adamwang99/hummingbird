# Hummingbird: plan and handover

A tiny, offline English text-to-speech app for Windows. Free forever: no licence
code, no ads, no account. Separate from Adam TTS.

## Decided by the owner (2026-12-23)

- Written in Rust, as small and fast as possible. Target: one exe under 10 MB.
- Voices, picked by ear on 2026-12-24: Fenrir (default), Bella, Adam, Michael and
  Heart. Nicole was tried and left out. Emma and Lewis are British and would need
  2 MB more pronunciation data. The vectors come unchanged from
  `KingNish/Chotu-TTS-v0.3` (Apache-2.0).
- Two ways of reading: Normal and Whisper, plus a speed control. Other moods were tried and rejected by ear; do not add them
  and do not advertise "expression".
- English only in 1.0. The Vietnamese Chotu voice found online has an unknown
  owner and must never be shipped.
- Updates itself, keeps settings and text.
- Build a trial on the owner's machine first. NOTHING PUBLIC (no public
  repository, no release) until the owner has tried it and says yes.

## Engine facts

- `assets/voice-model.onnx` is Chotu TTS v0.3 int8_mm (KingNish, Apache-2.0).
  24 kHz mono. Inputs: phoneme_chunk, voice_vec [1,224], commit_len, and state
  tensors that start at zero; each `new_X` output becomes the next `X`.
- Loop (see `tools/reference/chay.py`): chunks of 2, 10, 18, ... phonemes, with 2
  extra phonemes of lookahead in phoneme_chunk; commit_len is the chunk without
  the lookahead. State starts again for each sentence; 0.2 s pause between them.
- Pronunciation: crate `uccharan`, `kokoro_english(text, Lang::EnUs)` after
  `load_kokoro` with `assets/kokoro-en-us.ucd`; then symbols to ids with
  `src/vocab.rs`, with 0 at both ends. Expected results: `tests/pronunciation.json`.
- Whisper and speed are edits of float32 weights in the model file (see
  `tools/reference/sacthai.py`). Byte offsets in this exact file:
  - 238153: `pred.dur_head.2.bias` [1] = 1.0813884; subtract ln(speed).
    (274989 in the converted file that the app uses, see below.)
  - 253436 (converted: 290272): `pred.out_head.bias` [88]; whisper = [1] -= 30, [50..55] += 8,
    [87] -= 0.5, with speed x 0.9. Whisper comes out about 8 dB quieter: add gain.
  Add a test that checks the original values at these offsets.
- Do not split sentences after "Dr.", "St.", "p.m.", decimals and so on.
- Long text (owner's wish, 2026-12-24): no length limit. Each sentence is made and
  handed on by itself; WAV files are written while the sound is made and get
  their name when complete. A WAV file holds at most 24 hours.
- Pauses use the marks of Adam TTS: `[nghỉ 0.5s]`, `[pause 2s]`, `<break:500ms>`,
  `<break time="1.5s"/>`, up to 60 s. A mark replaces the usual pause. The usual
  pauses after a sentence (0.2 s) and a paragraph (0.5 s) are in the options.
- Reading from the cursor begins with the whole sentence that holds it. Stopping
  puts the cursor at the sentence being heard, unless the text or the cursor was
  changed since reading began.

## Design

- Runtime: `rten` with `ModelOptions::with_ops(op_registry!(...))` listing only the
  operators used: Add And Cast Clip Concat ConstantOfShape Conv Cos CumSum Div
  DynamicQuantizeLinear Equal Erf Exp Expand Floor Gather Greater GreaterOrEqual
  LayerNormalization LessOrEqual Log MatMul MatMulInteger Mod Mul Neg Pad Pow
  Range Reciprocal ReduceMean ReduceSum Reshape Round Shape Sigmoid Sin Slice
  Softmax Sqrt Squeeze Sub Tanh Transpose Unsqueeze Where (and If).
  Use one thread. Works since 2026-12-23, with a converted model:
  - rten's 8-bit product saturates on x86 without AVX512-VNNI (most PCs) and gave
    wrong sound. `tools/convert_model.py` turns `voice-model.onnx` into
    `voice-model-rten.onnx`, where each MatMulInteger is an exact float MatMul.
    Do not go back to the original file in the app.
  - Compare sample by sample only for the first half second. The model rounds its
    own values to 8 bits, so a change of 1e-6 in the input makes onnxruntime
    itself drift away from its own result later in the sentence.
- Window: plain Win32 through `windows-sys`, native edit box and owner-drawn
  native buttons (keyboard and screen readers keep working), GDI+ for smooth
  shapes. Clean, light background, navy #1B2747 and gold #D89B2B, Vietnamese
  visible text, details behind a small button. One window only (single instance).
- Sound: waveOut, playing while it is still being made. Save as WAV.
- Update: WinHTTP + BCrypt SHA-256 + ed25519 signature over version, size and
  hash. Look 10 s after start and every 6 h, download beside the exe, swap on
  close or with "Restart now", with the old exe kept until the next start. Can be
  switched off. The feed is `update.txt` of the newest GitHub release; the public
  key is given at build time and without it updating is off.
  For the trial, test with a throwaway key and a local feed.
- Settings and the last text live in %APPDATA%\Hummingbird, never touched by updates.
  HUMMINGBIRD_DATA overrides the folder for tests.
- Command line for tests: `--say TEXT --out FILE [--voice heart] [--whisper] [--speed N]`.

## Commands

- Work: `cargo build --profile quick` and `cargo test --profile quick` (seconds).
  Trial exe: `cargo build --release` (minutes), then copy it to `ban-thu\`.
- Window: `python tools/test_window.py target/quick/Hummingbird.exe FOLDER`.
- Updating: `python tools/test_update.py FOLDER`.
- Engine: `cargo run --profile quick --example compare -- REFERENCE.f32 TEXT`.
- Release: raise the version in Cargo.toml, commit, push, then
  `python tools/release.py KEY_FILE --publish`. Without `--publish` it only makes
  the files. `examples/sign_update.rs` makes keys.
- Pictures: `python tools/make_art.py` (window), `python tools/make_banner.py`.

## Before anything is public

- A real signing key made with the owner; never in the repository.
- Prove an upgrade 1.0.0 -> 1.0.1 on the real channel.
- Commits use the GitHub noreply address for author and committer.

## Order of work for the trial

1. Engine. Prove its sound matches onnxruntime: reference
   `D:\ChickenTTS-rs\bench\chotu\ra\ref0.f32` (float32, 24 kHz, 68700 samples,
   first text in `tests/pronunciation.json`, Michael, no style), made by `ref.py`
   there with the Python in `moi-truong`.
2. Normal and Whisper, speed, sentence splitting, WAV, test command line.
3. Window, playback, single instance, icon.
4. Self-update with a throwaway key and a local feed: a real 1.0.0 to 1.0.1 swap
   that keeps settings and text; bad signature refused; older version refused;
   nothing fetched when switched off.
5. Tests, a screenshot looked at, measured size, start time, first sound, speed.

Done: one exe in `ban-thu\` (gitignored), checks reported with real numbers, work
committed and pushed to the private repository.

## Rules while working

- Libraries approved by the owner: running the model, English pronunciation, the
  Windows interface, signature checking. Ask before any other; explain a
  build-only one for the icon.
- Never open the app on the owner's desktop in tests: use an invisible desktop as
  `D:\ChickenTTS-rs\bench\hidden.py` does, capture with PrintWindow, stay silent.
  Stop only programs you started.
- Do not change Adam TTS (`D:\ChickenTTS-rs`, `D:\ChickenTTS-nghe-thu`) or its keys.
- Check author and committer before each push.

## The owner's wishes of 2026-12-24

- The window is in English only. Marks such as `[nghỉ 1s]` in old texts still work.
- Few, grouped buttons; Settings and About open one panel in turn.
- A hummingbird as the background; an About like in the owner's other programs.
- Updates come by themselves when the repository has a new release, and never
  touch the text or the settings: these are in %APPDATA%, and the first start of
  another version copies them to `backup` before anything is saved.
- Say it with: tiny, for modest PCs, fast, free forever, 100% local. Only with
  measured numbers (`docs/MARKETING.md`).
