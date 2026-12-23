"""Draw assets/hummingbird.ico (needs Pillow): a gold hummingbird on navy."""
import sys
from pathlib import Path

from PIL import Image, ImageDraw

NAVY, GOLD, LIGHT = (27, 39, 71, 255), (216, 155, 43, 255), (246, 205, 122, 255)
S = 1024


def curve(*points, steps=40):
    """A chain of cubic curves: start, then (control, control, end) again and again."""
    out = [points[0]]
    for i in range(1, len(points), 3):
        a, (b, c, d) = out[-1], points[i : i + 3]
        for k in range(1, steps + 1):
            t = k / steps
            u = 1 - t
            out.append(
                tuple(u**3 * a[j] + 3 * u * u * t * b[j] + 3 * u * t * t * c[j] + t**3 * d[j] for j in (0, 1))
            )
    return out


def draw():
    image = Image.new("RGBA", (S, S))
    d = ImageDraw.Draw(image)
    d.rounded_rectangle((16, 16, S - 16, S - 16), 220, fill=NAVY)
    # Far wing, behind the body.
    d.polygon(curve((505, 470), (470, 330), (500, 200), (590, 110), (640, 240), (640, 370), (585, 480)), fill=LIGHT)
    # Beak, head, breast, tail and back in one outline.
    body = curve(
        (930, 300), (850, 318), (800, 330), (752, 352),
        (752, 440), (715, 520), (640, 590),
        (560, 665), (440, 705), (350, 770),
        (300, 810), (250, 860), (190, 910),
        (205, 830), (240, 760), (290, 690),
        (340, 610), (400, 540), (490, 455),
        (540, 405), (560, 270), (660, 258),
        (715, 252), (742, 275), (756, 305),
        (810, 300), (870, 298), (930, 300),
    )
    d.polygon(body, fill=GOLD)
    # Near wing, swept back.
    d.polygon(curve((600, 480), (480, 420), (300, 330), (110, 330), (170, 470), (330, 580), (540, 590), (590, 570), (615, 525), (600, 480)), fill=LIGHT)
    d.ellipse((672, 296, 706, 330), fill=NAVY)
    return image


image = draw()
root = Path(__file__).resolve().parent.parent
sizes = [16, 20, 24, 32, 40, 48, 64, 256]
frames = [image.resize((n, n), Image.LANCZOS) for n in sizes]
frames[-1].save(root / "assets" / "hummingbird.ico", sizes=[(n, n) for n in sizes], append_images=frames[:-1])
if len(sys.argv) > 1:
    sheet = Image.new("RGBA", (640, 300), (255, 255, 255, 255))
    x = 10
    for f in reversed(frames):
        sheet.paste(f, (x, 20), f)
        x += f.width + 12
    sheet.save(sys.argv[1])
