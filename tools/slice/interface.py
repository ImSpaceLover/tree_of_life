"""The interface's pictures, for godot/ui/art: the frames of the supplied pouch and loom,
the compass without its needle and the bar with empty orbs (the game draws what moves),
and an icon of every model that can be carried.

    python3 -I tools/slice/interface.py Pouch-and-Loom.html   (the supplied page)
    python3 tools/slice/interface.py                          (icons only)
"""
import base64
import io
import math
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import numpy as np
from PIL import Image

import glb

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../..")
OUT = os.path.join(ROOT, "godot/ui/art")
KEY = (1, 254, 3)


def save(im, name):
    path = os.path.join(OUT, name + ".png")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    im.save(path, optimize=True)


def hexes(*all):
    return np.array([[int(h[i:i + 2], 16) for i in (0, 2, 4)] for h in all], float)


def disc(size, middle, r):
    y, x = np.mgrid[0:size[1], 0:size[0]]
    return np.hypot(x + 0.5 - middle[0], y + 0.5 - middle[1]) <= r


def frames(pic):
    """Pouch and loom at the size they are drawn, cleaned of faint pixels in the middle."""
    for name, box, size in (("bag", (0, 0, 874, 887), (336, 332)), ("loom", (875, 0, 1774, 887), (346, 340))):
        im = np.array(pic["frames"].crop(box).resize(size, Image.LANCZOS))
        im[..., 3] = np.where(im[..., 3] > 110, 255, 0)
        save(Image.fromarray(im), name)


def compass(pic):
    im = np.array(pic["dial"])
    rng = np.random.default_rng(5)
    on = disc((80, 80), (41.5, 41.5), 17.6)
    ground = hexes("4b2a2a", "472727", "512d2c", "3f2324", "56322f")
    im[on, :3] = ground[rng.choice(5, on.sum(), p=(0.4, 0.25, 0.2, 0.1, 0.05))]
    # a little rose in place of the needle
    for i in range(16):
        a = math.tau * i / 16
        r = 14.5 if i % 4 == 0 else 15.5
        x, y = 41 + r * math.sin(a), 41 - r * math.cos(a)
        im[int(round(y)), int(round(x)), :3] = hexes("ca8546" if i % 4 == 0 else "6d4034")[0]
    save(Image.fromarray(im), "dial")


ORBS = {"health": ((45.5, 39.5), ("2a0610", "4d0815", "740d1d", "96141f", "b52a2c", "cf4b3d")),
        "mana": ((199.5, 39.5), ("2b1410", "55260f", "88430f", "b9641a", "dd8c33", "f6bd62"))}
ORB_R = 18.6


def bar(pic):
    im = np.array(pic["bar0"])
    for name, ((cx, cy), ramp) in ORBS.items():
        on = disc((240, 75), (cx, cy), ORB_R)
        y, x = np.mgrid[0:75, 0:240]
        dx, dy = (x + 0.5 - cx) / ORB_R, (y + 0.5 - cy) / ORB_R
        full = np.zeros((38, 38, 4), np.uint8)
        # liquid: brighter low in the middle, in steps with a dithered edge
        shade = 5.2 - 4.1 * np.hypot(dx * 0.9, (dy - 0.55) * 0.75) + 0.45 * ((x + y) % 2)
        lit = hexes(*ramp)[np.clip(shade, 0, 5).astype(int)]
        x0, y0 = int(cx - 19), int(cy - 19)
        full[..., :3] = lit[y0:y0 + 38, x0:x0 + 38]
        full[..., 3] = 255 * on[y0:y0 + 38, x0:x0 + 38]
        save(Image.fromarray(full), "orb_" + name)
        glass = np.clip(2.6 - 2.2 * np.hypot(dx, dy) + 0.4 * ((x + y) % 2), 0, 2).astype(int)
        im[on, :3] = hexes("120b12", "1a1118", "24181f")[glass][on]
        shine = np.zeros((38, 38, 4), np.uint8)
        for t in np.linspace(-2.45, -1.75, 24):
            sx, sy = 19 + 14 * math.cos(t), 19 + 14 * math.sin(t)
            shine[int(sy), int(sx)] = (255, 231, 190, 235)
        save(Image.fromarray(shine), "orb_shine")
    for i in range(4):  # wells without what was painted in them
        x = 84 + 25 * i + (1 if i > 1 else 0)
        y0, y1 = 28, 51
        ground = "4a1a1a" if i == 0 else "190f17"
        for yy in range(y0, y1):
            w = 10 - max(0, 32 - yy) // 1 if i else 10
            im[yy, x - w:x + w + 1, :3] = hexes(ground)[0]
    im[57:61, 72:173, :3] = np.where((im[57:61, 72:173, :3].astype(int)[..., 1:2] > 90) & (im[57:61, 72:173, 3:] > 0), hexes("4a2c26")[0], im[57:61, 72:173, :3])
    plain, chosen = wells(im)
    save(Image.fromarray(plain), "bar")
    save(Image.fromarray(chosen), "place")


def wells(im):
    """The bar with four wells alike, and the gilded one as a picture of its own: the game
    lays it over the place that is selected."""
    plain = im.copy()
    plain[18:25, 74:95] = im[18:25, 99:120]
    plain[25:54, 72:97] = im[25:54, 97:122]
    box = (slice(18, 54), slice(72, 97))
    chosen = im[box].copy()
    chosen[(im[box] == plain[box]).all(-1)] = 0
    return plain, chosen


def icon(path, size, **how):
    """A picture with nothing behind it. Edges stay hard: the interface is pixels."""
    mesh = glb.read(path)
    im = glb.picture(mesh, size, back=KEY, **how)
    out = np.dstack([im, np.where((im == KEY).all(-1), 0, 255).astype(np.uint8)])
    solid = out[..., 3] > 0
    near = np.zeros_like(solid)
    for dy, dx in ((0, 1), (0, -1), (1, 0), (-1, 0)):
        near |= np.roll(solid, (dy, dx), (0, 1))
    out[near & ~solid] = (22, 15, 22, 255)  # an ink line round it
    return Image.fromarray(out)


def icons():
    folder = os.path.join(ROOT, "godot/models/items")
    for f in sorted(os.listdir(folder)):
        if f.endswith(".glb"):
            wand = f.endswith("_wand.glb")
            save(icon(os.path.join(folder, f), 72, yaw=0.5, pitch=0.3, roll=-0.7 if wand else 0.0), "items/" + f[:-4])
    for f in ("grafting", "loom"):
        path = os.path.join(ROOT, f"godot/models/stations/{f}.glb")
        save(icon(path, 72, yaw=0.45, pitch=0.25), "items/" + f)
    save(icon(os.path.join(ROOT, "godot/models/stations/grafting.glb"), 300, yaw=0.3, pitch=0.3), "grafting")


if __name__ == "__main__":
    if len(sys.argv) > 1:
        text = open(sys.argv[1]).read()
        pic = {}
        for m in re.finditer(r'["\']?(\w+)["\']?\s*[:=]\s*["\'`]data:image/\w+;base64,([^"\'`]+)', text):
            pic[m[1]] = Image.open(io.BytesIO(base64.b64decode(m[2]))).convert("RGBA")
        frames(pic)
        compass(pic)
        bar(pic)
    icons()
