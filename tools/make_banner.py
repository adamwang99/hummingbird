"""Draws the banner, 1280 by 640: `python tools/make_banner.py`.

The size suits GitHub's social preview. The numbers were measured (see
docs/MARKETING.md); measure again before changing them.
"""
import base64

from make_art import BIRD, FLOWERS, ROOT, pixels, svg

FACTS = [("9.5 MB", "one file, no installer"), ("35×", "real time on one CPU core"), ("50 MB", "of memory is enough to read"), ("100%", "on your PC, no cloud")]
FONT = 'font-family="Segoe UI, sans-serif"'


def fact(i, number, words):
    x = 64 + i * 292
    return (
        f'<rect x="{x}" y="504" width="276" height="88" rx="18" fill="#fff" fill-opacity=".94"/>'
        f'<text x="{x + 22}" y="546" {FONT} font-size="32" font-weight="700" fill="#1b2747">{number}</text>'
        f'<text x="{x + 22}" y="574" {FONT} font-size="17" fill="#5a6378">{words}</text>'
    )


LOGO = base64.b64encode((ROOT / "docs" / "images" / "adam-logo.png").read_bytes()).decode()

BANNER = (
    '<linearGradient id="sky" x1="0" y1="0" x2="1" y2=".25"><stop offset="0" stop-color="#16213f"/><stop offset=".42" stop-color="#3e3468"/>'
    '<stop offset=".72" stop-color="#c4686e"/><stop offset="1" stop-color="#fabe68"/></linearGradient>'
    '<radialGradient id="sun" cx=".5" cy=".5" r=".5"><stop offset="0" stop-color="#ffe7b0" stop-opacity=".75"/><stop offset="1" stop-color="#ffe7b0" stop-opacity="0"/></radialGradient>'
    '<rect width="1280" height="640" fill="url(#sky)"/><circle cx="850" cy="230" r="330" fill="url(#sun)"/>'
    + f'<g transform="translate(944 -14) scale(.82)">{FLOWERS}</g><g transform="translate(556 -4) scale(.84)">{BIRD}</g>'
    + f'<image x="64" y="26" width="62" height="62" href="data:image/png;base64,{LOGO}"/>'
    + f'<text x="60" y="176" {FONT} font-size="78" font-weight="700" fill="#fff">Hummingbird</text>'
    + f'<text x="64" y="232" {FONT} font-size="33" font-weight="600" fill="#f7dfc4">Your words take flight.</text>'
    + f'<text x="64" y="296" {FONT} font-size="24" fill="#fff">Natural English speech for Windows,</text>'
    + f'<text x="64" y="330" {FONT} font-size="24" fill="#fff">even on a modest PC.</text>'
    + '<rect x="64" y="368" width="196" height="50" rx="25" fill="#d89b2b"/>'
    + f'<text x="162" y="401" {FONT} font-size="23" font-weight="700" fill="#1b2747" text-anchor="middle">Free forever</text>'
    + "".join(fact(i, *f) for i, f in enumerate(FACTS))
)

if __name__ == "__main__":
    pixels(svg(1280, 640, BANNER), 1280, 640, ROOT / "docs" / "images" / "banner.png")
