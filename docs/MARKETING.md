# Words and numbers for telling people about Hummingbird

The banner is `docs/images/banner.png` (1280 by 640, also right for GitHub's
social preview).

## In one line

- Your words take flight.
- Natural English speech in one 9.5 MB file. Free forever, 100% on your PC.

## Short

Hummingbird reads English aloud on any modest Windows PC. One 9.5 MB file, no
installer, no account, no cloud, no graphics card. One CPU core makes an hour of
speech in less than two minutes. Free forever.

## Post

> Most text-to-speech wants a cloud account or a big graphics card.
> Hummingbird wants 9.5 MB.
>
> ✔ One file: download, open, listen
> ✔ About 35× faster than real time on a single CPU core
> ✔ Less than 50 MB of memory while reading
> ✔ Your text never leaves your PC
> ✔ Free forever
>
> Five voices, whispering, exact pauses, texts of any length.

## Where the numbers come from

Release of 2026-12-24, on an Intel Xeon E5-2680 v4 at 2.40 GHz (2016), Windows 11.

| Claim | Measured |
| --- | --- |
| 9.5 MB | size of `Hummingbird.exe` |
| About 35× on one core | 154 s of sound, program held to one logical CPU: 34 to 40 times real time in six runs |
| Less than 50 MB of memory | working set while reading: 47 MB; waiting: 36 MB; while saving a text of 56,000 letters: 80 MB |
| Hours of text | 74 minutes of sound saved in one go in 88 s |
| 100% on your PC | the only address in the program that it contacts by itself is the update feed |

Do not claim: other languages, moods or "expression", or tests on particular
old PCs. None was tried yet; only the single core was.
