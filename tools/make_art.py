"""Draws the hummingbird and the flowers of the window: `python tools/make_art.py`.

Writes assets/hummingbird.png and assets/flowers.png. Microsoft Edge turns the
drawings into pixels, without a window.
"""
import math
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EDGE = Path("C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe")


def feather(x, y, angle, length, width, fill, opacity=1.0):
    """A long leaf that starts at (x, y); 0 degrees points right, 90 up."""
    l, w = length, width
    shape = f"M0,0 C{l*.25},{-w*.55} {l*.72},{-w*.75} {l},0 C{l*.8},{w*.42} {l*.35},{w*.5} 0,0Z"
    quill = f"M{l*.05},0 C{l*.35},{-w*.1} {l*.7},{-w*.12} {l*.96},0"
    return (
        f'<g transform="translate({x:.1f} {y:.1f}) rotate({-angle:.1f})" opacity="{opacity}">'
        f'<path d="{shape}" fill="url(#{fill})" stroke="#0e3a4a" stroke-opacity=".28" stroke-width="1.2"/>'
        f'<path d="{quill}" fill="none" stroke="#fff" stroke-opacity=".38" stroke-width="1.6"/></g>'
    )


def wing(x, y, first, last, long, short, count, width, fill, opacity=1.0):
    """Feathers in a fan, the longest one last and on top."""
    out = []
    for i in range(count):
        t = i / (count - 1)
        length = short + (long - short) * t**0.8
        reach = 26 * (1 - t)
        a = first + (last - first) * t
        bx = x + reach * math.cos(math.radians(a + 60))
        by = y - reach * math.sin(math.radians(a + 60))
        out.append(feather(bx, by, a, length, width * (0.85 + 0.3 * (1 - t)), fill, opacity))
    return "".join(out)


def scales():
    """Small shining feathers on the throat."""
    out = []
    for row in range(13):
        for i in range(7):
            x = 366 + i * 12 + (row % 2) * 6 - row * 2.2
            y = 196 + row * 10.5 + i * 1.6
            out.append(f'<ellipse cx="{x:.1f}" cy="{y:.1f}" rx="8" ry="7" fill="url(#scale)" opacity=".8"/>')
    return "".join(out)


DEFS = """
<linearGradient id="back" x1=".75" y1="0" x2=".2" y2="1"><stop offset="0" stop-color="#5fe0b4"/><stop offset=".35" stop-color="#1fa694"/><stop offset=".75" stop-color="#127088"/><stop offset="1" stop-color="#1c3f78"/></linearGradient>
<linearGradient id="belly" x1=".8" y1="0" x2=".25" y2="1"><stop offset="0" stop-color="#fff3d6"/><stop offset=".55" stop-color="#f3dcae"/><stop offset="1" stop-color="#8fb9a8"/></linearGradient>
<linearGradient id="near" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#127f8a"/><stop offset=".35" stop-color="#2fb7ae"/><stop offset=".75" stop-color="#8fdcd0"/><stop offset="1" stop-color="#e2f8ee"/></linearGradient>
<linearGradient id="far" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#2a5f93"/><stop offset=".5" stop-color="#6fa6cf"/><stop offset="1" stop-color="#d9ecf7"/></linearGradient>
<linearGradient id="tail" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#14808a"/><stop offset=".6" stop-color="#2a63a8"/><stop offset="1" stop-color="#4a4c9c"/></linearGradient>
<linearGradient id="throat" x1=".7" y1="0" x2=".3" y2="1"><stop offset="0" stop-color="#ff9d3c"/><stop offset=".45" stop-color="#f0466b"/><stop offset="1" stop-color="#a92a86"/></linearGradient>
<radialGradient id="scale" cx=".6" cy=".25" r=".8"><stop offset="0" stop-color="#ffd98a"/><stop offset=".45" stop-color="#f8607a" stop-opacity=".75"/><stop offset="1" stop-color="#a02580" stop-opacity=".2"/></radialGradient>
<linearGradient id="beak" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#2a2f4a"/><stop offset="1" stop-color="#59617f"/></linearGradient>
<radialGradient id="shine" cx=".5" cy=".5" r=".5"><stop offset="0" stop-color="#d7ffe9" stop-opacity=".85"/><stop offset="1" stop-color="#d7ffe9" stop-opacity="0"/></radialGradient>
<linearGradient id="petal" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#d4295f"/><stop offset=".5" stop-color="#f7637c"/><stop offset="1" stop-color="#ffc0a6"/></linearGradient>
<linearGradient id="petalback" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#b3205a"/><stop offset="1" stop-color="#f58a8f"/></linearGradient>
<linearGradient id="tube" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#5f9a5e"/><stop offset=".35" stop-color="#e0607a"/><stop offset="1" stop-color="#c02a5e"/></linearGradient>
<linearGradient id="leaf" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#1f6b5c"/><stop offset="1" stop-color="#7cc78f"/></linearGradient>
<linearGradient id="leafdark" x1="0" y1="0" x2="1" y2="0"><stop offset="0" stop-color="#155049"/><stop offset="1" stop-color="#3f9478"/></linearGradient>
<clipPath id="throatclip"><path d="M446,199 C450,236 436,290 400,322 C374,316 356,296 350,270 C364,250 384,240 404,232 C424,224 438,212 446,199Z"/></clipPath>
"""

# Faces right, about 600 by 600.
BIRD = (
    wing(352, 268, 66, 112, 262, 120, 9, 38, "far", 0.93)
    + "".join(feather(262, 440, a, l, 26, "tail") for a, l in [(262, 96), (218, 118), (253, 122), (227, 138), (244, 140), (235, 148)])
    + '<path d="M446,206 C450,250 440,300 418,342 C392,392 330,438 262,462 C246,468 236,462 240,448 C250,392 276,330 312,280 C330,254 340,232 346,208 C352,170 384,150 414,156 C436,160 446,180 446,206Z" fill="url(#belly)"/>'
    + '<path d="M448,200 C440,214 420,226 396,236 C366,248 350,268 340,300 C326,352 300,410 258,464 C246,468 236,462 240,448 C250,392 276,330 312,280 C330,254 338,232 344,206 C352,168 384,148 414,154 C434,158 446,176 448,200Z" fill="url(#back)"/>'
    + '<g clip-path="url(#throatclip)"><rect x="330" y="196" width="130" height="130" fill="url(#throat)"/>' + scales() + "</g>"
    + '<path d="M441,180 C480,174 530,164 592,143 C534,176 486,192 445,199 C440,196 438,186 441,180Z" fill="url(#beak)"/>'
    + '<ellipse cx="398" cy="178" rx="34" ry="18" fill="url(#shine)" transform="rotate(-18 398 178)"/>'
    + '<path d="M398,197 C408,184 428,184 436,195 C428,208 408,210 398,197Z" fill="#0d2230" opacity=".45"/>'
    + '<circle cx="418" cy="195" r="10.5" fill="#0b1524"/><circle cx="421.500" cy="191" r="3.300" fill="#fff"/>'
    + '<path d="M398,206 C392,212 384,214 377,213" stroke="#fff" stroke-width="5" stroke-linecap="round" fill="none" opacity=".85"/>'
    + wing(322, 296, 208, 142, 318, 112, 13, 44, "near")
    + '<path d="M352,268 C330,262 300,268 282,290 C286,316 306,330 326,330 C344,318 356,292 352,268Z" fill="url(#back)"/>'
    + '<ellipse cx="318" cy="292" rx="24" ry="13" fill="url(#shine)" transform="rotate(-32 318 292)" opacity=".7"/>'
)


def petal(angle, length, width, fill):
    l, w = length, width
    return f'<path transform="rotate({angle})" d="M0,0 C{l*.2},{-w*.7} {l*.75},{-w} {l},{-w*.12} C{l*1.04},0 {l*1.04},{w*.05} {l},{w*.12} C{l*.75},{w} {l*.2},{w*.7} 0,0Z" fill="url(#{fill})" stroke="#a3254f" stroke-opacity=".25" stroke-width="1.5"/>'


def flower(x, y, turn, size):
    """An open blossom; its throat looks along `turn` degrees."""
    petals = "".join(petal(a, l, w, f) for a, l, w, f in [
        (-100, 92, 34, "petalback"), (100, 92, 34, "petalback"), (-58, 112, 38, "petal"), (58, 112, 38, "petal"), (0, 118, 42, "petal")])
    threads = "".join(f'<path d="M6,0 Q44,{c*.4:.0f} 82,{c}" stroke="#fff0c2" stroke-width="3" fill="none"/><circle cx="82" cy="{c}" r="5" fill="#ffc94d"/>' for c in (-22, -4, 15))
    tube = '<path d="M-92,-9 C-60,-14 -24,-26 4,-30 L4,30 C-24,26 -60,14 -92,9Z" fill="url(#tube)"/>'
    return f'<g transform="translate({x} {y}) rotate({turn}) scale({size})">{tube}{petals}<circle r="17" fill="#8e1f4d" opacity=".55"/>{threads}</g>'


def leaf(x, y, turn, size, fill="leaf"):
    return (f'<g transform="translate({x} {y}) rotate({turn}) scale({size})"><path d="M0,0 C40,-46 120,-50 176,0 C120,40 40,36 0,0Z" fill="url(#{fill})"/>'
            '<path d="M6,0 C60,-8 110,-8 164,0" stroke="#fff" stroke-opacity=".35" stroke-width="3" fill="none"/></g>')


# Hangs in from the top right corner, 420 by 400.
FLOWERS = (
    '<path d="M424,40 C350,70 300,112 262,172 M330,92 C318,190 330,240 352,286" stroke="#2f7a63" stroke-width="9" fill="none" stroke-linecap="round"/>'
    + leaf(338, 88, 160, 1.02) + leaf(372, 66, 78, 0.95, "leafdark") + leaf(400, 52, 20, 0.7)
    + flower(196, 204, 172, 1.02) + flower(352, 318, 128, 0.72)
)


def svg(width, height, inside, box=None):
    box = box or f"0 0 {width} {height}"
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="{box}"><defs>{DEFS}</defs>{inside}</svg>'


def pixels(drawing, width, height, target):
    """Turns an SVG drawing into a PNG file with a clear background."""
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as folder:
        page = Path(folder) / "page.html"
        page.write_text(f'<!doctype html><meta charset="utf8"><style>body{{margin:0}}svg{{display:block}}</style>{drawing}', encoding="utf8")
        subprocess.run(
            [EDGE, "--headless=new", "--disable-gpu", "--hide-scrollbars", "--no-first-run", f"--user-data-dir={folder}/profile",
             "--default-background-color=00000000", f"--window-size={width},{height}", f"--screenshot={target}", page.as_uri()],
            check=True, capture_output=True, timeout=60,
        )


if __name__ == "__main__":
    for name, drawing, w, h in [("hummingbird", BIRD, 600, 600), ("flowers", FLOWERS, 420, 400)]:
        # Enough for a screen at 250 %; larger pictures make the start slower.
        width, height = w * 5 // 8, h * 5 // 8
        pixels(svg(width, height, drawing, f"0 0 {w} {h}"), width, height, ROOT / "assets" / f"{name}.png")
