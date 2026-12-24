# Hummingbird for AI agents

Hummingbird is one Windows program that reads **English** text into a WAV file. It
works offline, needs no key and no installation, and opens no window when it gets
options. This page is all an agent needs. It describes version 1.1.0 and newer;
`Hummingbird.exe --help` shows the version you have.

## Make a voice-over

1. Write the text to a UTF-8 file. Leave an empty line between paragraphs.
2. Run one command and wait for it.

PowerShell, where `| Out-Host` is needed: without a pipe PowerShell does not wait.

```powershell
.\Hummingbird.exe --file script.txt --out voice.wav --voice bella | Out-Host
```

Git Bash, where nothing else is needed:

```bash
./Hummingbird.exe --file script.txt --out voice.wav --voice bella
```

Python:

```python
import subprocess

done = subprocess.run(
    ["Hummingbird.exe", "--file", "script.txt", "--out", "voice.wav"],
    capture_output=True, encoding="utf8",
)
if done.returncode:
    raise RuntimeError(done.stderr)
answer = dict(line.split(": ", 1) for line in done.stdout.splitlines())
print(answer["file"], float(answer["seconds"]))
```

## The answer

| | Exit code | Where | What |
| --- | --- | --- | --- |
| Worked | 0 | standard output | `file: ` and the full path, then `seconds: ` and the length |
| Not all English | 0 | standard output | the same, then a line that starts with `warning: ` |
| Failed | 1 | error output | the reason; an older file of that name is left as it was |

The sound is 24,000 Hz, 16 bit, mono. Use `seconds` to time pictures and captions.

## Options

| Option | Meaning | Usual |
| --- | --- | --- |
| `--file FILE` | A text file of any length, in UTF-8 or UTF-16 | |
| `--say TEXT` | The text itself, for a sentence or two, instead of `--file` | |
| `--out FILE.wav` | Where the sound goes. **Replaces a file that is there.** The folder must exist | |
| `--voice NAME` | `fenrir`, `bella`, `adam`, `michael` or `heart` | `fenrir` |
| `--whisper` | Whisper instead of speaking | off |
| `--speed N` | 0.5 to 2 | 1 |
| `--sentence-pause S` | Seconds of silence after a sentence, 0 to 3 | 0.2 |
| `--paragraph-pause S` | Seconds of silence after a paragraph, 0 to 3 | 0.5 |
| `--voices` | List the voices, one name per line | |
| `--help` | Show the version and all options | |

## Write text that sounds good

- `[pause 2s]` in the text is exactly two seconds of silence, in place of the
  usual pause: `Ready? [pause 1.5s] Go.` The longest is 60 seconds.
- Take out what is not to be spoken, such as Markdown signs, links and emoji.
- Spell out names and short forms that are read wrongly.
- Only English. Other languages come out wrong.

## Good to know

- Prefer `--file`: quotes and line breaks in `--say` depend on the shell, and
  Windows allows about 32,000 characters on a command line.
- One hour of sound takes about two minutes on an older processor, so give long
  texts enough time.
- One call makes one file. Do not start many at the same time: each keeps one
  processor core busy.
- The options leave the text and the settings in the window alone, and the window
  may be open at the same time.
- Never run the program without options: that opens its window.
