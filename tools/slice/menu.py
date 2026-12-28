"""The pictures of the menu, for godot/ui/art/menu: a hollow in the bark, a branch with
fruits, a slice of wood, leather boards and wooden tags. Heights are painted first; the
light, the shadows and the pixels come from them. The growths on them are the game's own.

    python3 tools/slice/menu.py [name ...]
"""
import math
import os
import sys

import numpy as np
from PIL import Image

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import glb
from interface import KEY, ROOT, hexes, save
from paint import ROWS

FINE = 3  # steps of the relief per pixel of the interface
INK = (22, 15, 22)
RAMPS = dict(ROWS)
for name, row in {
    "leather": "0E0A0F 181014 21151A 2C1B1E 422624 6E3F2C B06F3C E8AE63",
    "copper": "2A1418 5A2C22 955131 CA8546 FFD88A FFF0C4",
    "hollow": "0A070B 100B10 181015 22161B 2E1D20",
    "bark": "120C14 1F1420 33202A 4C2F30 6E4637 96643F BE8A55",
    "plank": "1B0F15 2E1820 472525 65362B 8A4C30 B4703F DDA35F",
    "ring": "2A1519 4A2723 6B3B2B 8E5636 B27A48 D3A268 EBCB92",
    "fruit": "7A3316 B65C1C DE8F2C F3BD4E FBDD84 FFF3C0",
    "blush": "57200F 8E3A12 C65A18 EB8629 FBB04C",
    "stem": "180C0E 28141A 3C2019 583121 7A4A2C",
    "petal": "2A0A16 4C1020 7A1B28 A83237 D06A5C EEB5A0",
    "thread": "4A3B3C 7D6A5F B8A287 E4D3B0 FFF4D6",
}.items():
    RAMPS[name] = hexes(*row.split())
MATS = list(RAMPS)


# noise -------------------------------------------------------------------------------------


def _hash(i, j, seed):
    h = (i.astype(np.int64) * 374761393 + j.astype(np.int64) * 668265263 + seed * 1274126177) & 0xFFFFFFFF
    h = ((h ^ (h >> 13)) * 1103515245) & 0xFFFFFFFF
    h = ((h ^ (h >> 16)) * 2654435761) & 0xFFFFFFFF
    return ((h ^ (h >> 15)) & 0xFFFF) / 65535.0


def noise(u, v, seed=0):
    """From -1 to 1, smooth, one wave to a unit."""
    i, j = np.floor(u), np.floor(v)
    a, b = u - i, v - j
    a, b = a * a * (3 - 2 * a), b * b * (3 - 2 * b)
    low = _hash(i, j, seed) * (1 - a) + _hash(i + 1, j, seed) * a
    high = _hash(i, j + 1, seed) * (1 - a) + _hash(i + 1, j + 1, seed) * a
    return 2 * (low * (1 - b) + high * b) - 1


def rough(u, v, seed=0):
    return 0.6 * noise(u, v, seed) + 0.3 * noise(2.1 * u, 2.1 * v, seed + 1) + 0.15 * noise(4.3 * u, 4.3 * v, seed + 2)


def plates(u, v, seed=0):
    """Irregular cells: a number for each, its middle's v, and how far its edge is."""
    i, j = np.floor(u), np.floor(v)
    best, second = np.full(u.shape, 9.0), np.full(u.shape, 9.0)
    which, mid = np.zeros(u.shape), np.zeros(u.shape)
    for dx in (-1, 0, 1):
        for dy in (-1, 0, 1):
            a, b = i + dx, j + dy
            px, py = a + 0.15 + 0.7 * _hash(a, b, seed), b + 0.15 + 0.7 * _hash(a, b, seed + 7)
            d = np.hypot(u - px, v - py)
            near = d < best
            second = np.where(near, best, np.minimum(second, d))
            which, mid = np.where(near, _hash(a, b, seed + 13), which), np.where(near, py, mid)
            best = np.where(near, d, best)
    return which, mid, second - best


def blur(a, r):
    """About Gaussian, `r` steps wide."""
    r = max(int(r), 1)
    for _ in range(2):
        for axis in (0, 1):
            pad = [(0, 0), (0, 0)]
            pad[axis] = (r + 1, r)
            c = np.cumsum(np.pad(a, pad, "edge"), axis)
            n = c.shape[axis]
            a = (np.take(c, range(2 * r + 1, n), axis) - np.take(c, range(0, n - 2 * r - 1), axis)) / (2 * r + 1)
    return a


# relief ------------------------------------------------------------------------------------


class Relief:
    def __init__(self, w, h, seed=1):
        self.w, self.h, self.seed = w, h, seed
        y, x = np.mgrid[0:h * FINE, 0:w * FINE]
        self.x, self.y = (x + 0.5) / FINE, (y + 0.5) / FINE
        self.z = np.full(self.x.shape, -99.0)
        self.mat = np.zeros(self.x.shape, int)
        self.tone = np.zeros(self.x.shape)
        self.lit = np.zeros(self.x.shape)
        self.rng = np.random.default_rng(seed)
        self.over = []

    def put(self, on, z, mat, tone, lit=0.0):
        on = on & (z > self.z)
        self.z = np.where(on, z, self.z)
        self.mat = np.where(on, MATS.index(mat), self.mat)
        self.tone = np.where(on, tone, self.tone)
        self.lit = np.where(on, lit, self.lit)

    def tube(self, points, radii, mat, z=0.0, tone=0.42, bark=0.0, smooth=True):
        """Round wood, root or thread along a line; `bark` breaks it into plates."""
        p = np.array(points, float)
        r = np.array(radii, float) if np.ndim(radii) else np.full(len(p), float(radii))
        if smooth and len(p) > 2:
            t = np.linspace(0, len(p) - 1, 12 * len(p))
            i = np.clip(t.astype(int), 0, len(p) - 2)
            f = (t - i)[:, None]
            a, b, c, d = p[np.maximum(i - 1, 0)], p[i], p[i + 1], p[np.minimum(i + 2, len(p) - 1)]
            p = 0.5 * (2 * b + (c - a) * f + (2 * a - 5 * b + 4 * c - d) * f**2 + (3 * b - a - 3 * c + d) * f**3)
            r = np.interp(t, np.arange(len(r)), r)
        far, along, side, wide = (np.full(self.x.shape, 1e9), *(np.zeros(self.x.shape) for _ in range(3)))
        s = 0.0
        for (a, b), (ra, rb) in zip(zip(p, p[1:]), zip(r, r[1:])):
            d = b - a
            n = math.hypot(*d)
            if n < 1e-6:
                continue
            t = np.clip(((self.x - a[0]) * d[0] + (self.y - a[1]) * d[1]) / n**2, 0, 1)
            dx, dy = self.x - a[0] - t * d[0], self.y - a[1] - t * d[1]
            rr = ra + (rb - ra) * t
            q = np.hypot(dx, dy) / np.maximum(rr, 0.1)
            near = q < far
            far = np.where(near, q, far)
            along = np.where(near, s + t * n, along)
            side = np.where(near, np.sign(dx * d[1] - dy * d[0]) * q, side)
            wide = np.where(near, rr, wide)
            s += n
        around = np.arcsin(np.clip(side, -1, 1)) * wide
        seed = self.seed + int(self.rng.integers(999))
        edge = 1 + (0.1 * noise(along / 7, side * 0 + 1, seed) + bark * 0.12 * noise(along / 3, side * 0, seed + 5))
        on = far < edge
        high = wide * np.sqrt(np.clip(1 - (far / edge) ** 2, 0, 1))
        grain = rough(along / 9, around / 1.6, seed)
        if bark:
            which, _, gap = plates(along / 15 + 0.4 * noise(along / 20, around / 9, seed), around / 6.5, seed)
            crack = np.clip(gap / 0.16, 0, 1)
            high = high + bark * (2.4 * which + 2.2 * crack - 2.2) + 0.5 * grain
            tone = tone + 0.2 * (which - 0.5) - 0.3 * (1 - crack) + 0.1 * grain
        else:
            high = high + 0.05 * wide * grain
            tone = tone + 0.13 * grain
        self.put(on, z + high, mat, tone)

    def dome(self, x, y, rx, ry, high, mat, z=0.0, tone=0.5, turn=0.0, lit=0.0):
        c, s = math.cos(turn), math.sin(turn)
        dx, dy = self.x - x, self.y - y
        u, v = (dx * c + dy * s) / rx, (dy * c - dx * s) / ry
        q = u * u + v * v
        self.put(q < 1, z + high * np.sqrt(np.clip(1 - q, 0, 1)), mat, tone, lit)

    def rivet(self, x, y, r=3.2, z=4.0):
        self.dome(x, y, r + 1, r + 1, 0.8, "copper", z, 0.12)
        self.dome(x, y, r, r, r * 0.9, "copper", z + 0.6, 0.5)

    def finish(self, outline=True, contrast=0.62):
        solid = self.z > -50
        floor = self.z[solid].min() - 3 if solid.any() else 0
        z = np.where(solid, self.z, floor)
        gy, gx = np.gradient(blur(z, 1), 1 / FINE)
        light = np.array([-0.52, -0.68, 0.62])
        light /= np.linalg.norm(light)
        n = np.sqrt(gx * gx + gy * gy + 1)
        shine = (-gx * light[0] - gy * light[1] + light[2]) / n
        shade = self.tone + contrast * (shine - light[2])
        # what lies low between high things is dark, and what stands up throws a shadow
        inside = np.where(solid, self.z, 0)
        full = np.maximum(blur(solid.astype(float), 9), 0.05)
        shade -= 0.045 * np.clip(blur(inside, 9) / full - self.z, 0, 9)
        dark = np.zeros(z.shape)
        for s in range(2, 27, 2):
            up = np.pad(z, ((s, 0), (int(s * 0.75), 0)), constant_values=floor)[:z.shape[0], :z.shape[1]]
            dark = np.maximum(dark, np.clip((up - z - 1.25 * s / FINE) / 2, 0, 1))
        shade -= 0.24 * dark
        rgb = np.zeros(z.shape + (3,))
        for i in np.unique(self.mat[solid]):
            ramp = RAMPS[MATS[i]]
            t = np.clip(shade, 0, 1) * (len(ramp) - 1)
            # steps with soft joins: painted, not airbrushed
            k = np.floor(t)
            t = k + np.clip((t - k - 0.25) / 0.5, 0, 1)
            col = np.stack([np.interp(t, np.arange(len(ramp)), ramp[:, c]) for c in range(3)], -1)
            here = solid & (self.mat == i)
            rgb[here] = col[here]
        rgb = rgb + (255 - rgb) * self.lit[..., None]
        part = solid.reshape(self.h, FINE, self.w, FINE).mean((1, 3))
        rgb = (rgb * solid[..., None]).reshape(self.h, FINE, self.w, FINE, 3).mean((1, 3)) / np.maximum(part, 1e-6)[..., None]
        on = part > 0.5
        out = np.zeros((self.h, self.w, 4), np.uint8)
        out[..., :3][on] = np.clip(rgb[on], 0, 255)
        out[..., 3] = 255 * on
        return ink(out) if outline else out


def ink(out):
    solid = out[..., 3] > 0
    near = np.zeros_like(solid)
    near[1:] |= solid[:-1]
    near[:-1] |= solid[1:]
    near[:, 1:] |= solid[:, :-1]
    near[:, :-1] |= solid[:, 1:]
    out[near & ~solid] = (*INK, 255)
    return out


# growths -----------------------------------------------------------------------------------


def growth(name, wide, yaw=0.3, pitch=0.25, roll=0.0, dim=1.0, flip=False):
    """One of the game's growths, about `wide` pixels wide or high."""
    k = 4
    im = glb.picture(glb.read(os.path.join(ROOT, f"godot/models/growths/{name}.glb")), int(wide * k), back=KEY, yaw=yaw, pitch=pitch, roll=roll)
    on = ~(im == KEY).all(-1)
    n = int(wide)
    part = on[:n * k, :n * k].reshape(n, k, n, k).mean((1, 3))
    rgb = (im * on[..., None])[:n * k, :n * k].reshape(n, k, n, k, 3).mean((1, 3)) / np.maximum(part, 1e-6)[..., None]
    out = np.zeros((n, n, 4), np.uint8)
    out[..., :3] = np.clip(rgb * dim, 0, 255)
    out[..., 3] = 255 * (part > 0.4)
    ys, xs = np.nonzero(out[..., 3])
    out = np.pad(out[ys.min():ys.max() + 1, xs.min():xs.max() + 1], ((1, 1), (1, 1), (0, 0)))
    out[out[..., 3] == 0] = 0
    return ink(out[:, ::-1].copy() if flip else out)


def lay(on, what, x, y, foot=True):
    """Put a picture on another, its foot (or its middle) at a place."""
    h, w, _ = what.shape
    x0, y0 = int(round(x - w / 2)), int(round(y - (h if foot else h / 2)))
    a0, b0 = max(x0, 0), max(y0, 0)
    a1, b1 = min(x0 + w, on.shape[1]), min(y0 + h, on.shape[0])
    if a1 <= a0 or b1 <= b0:
        return
    part = what[b0 - y0:b1 - y0, a0 - x0:a1 - x0]
    solid = part[..., 3] > 0
    on[b0:b1, a0:a1][solid] = part[solid]


def shimmer(on, x, y, r, col, strong=0.5):
    """Light on what is there already, in steps."""
    h, w, _ = on.shape
    yy, xx = np.mgrid[0:h, 0:w]
    k = np.clip(1 - np.hypot(xx + 0.5 - x, yy + 0.5 - y) / r, 0, 1) ** 1.6 * strong
    k = np.round(k * 10 + 0.35 * ((xx + yy) % 2)) / 10 * (on[..., 3] > 0)
    on[..., :3] = np.clip(on[..., :3] + k[..., None] * np.array(col), 0, 255)


def web(on, x, y, a0, a1, r, seed=1, strong=0.5):
    """A cobweb in a corner: spokes and sagging threads between them."""
    rng = np.random.default_rng(seed)
    n = 5
    angles = np.linspace(a0, a1, n) + rng.uniform(-0.05, 0.05, n)
    long = r * rng.uniform(0.78, 1.05, n)
    h, w, _ = on.shape

    def line(p, q, k):
        steps = int(max(abs(q[0] - p[0]), abs(q[1] - p[1]))) + 1
        for t in np.linspace(0, 1, steps + 1):
            i, j = int(round(p[0] + (q[0] - p[0]) * t)), int(round(p[1] + (q[1] - p[1]) * t))
            if 0 <= i < w and 0 <= j < h and on[j, i, 3]:
                on[j, i, :3] = on[j, i, :3] * (1 - k) + np.array((211, 182, 154)) * k

    for a, l in zip(angles, long):
        line((x, y), (x + l * math.cos(a), y + l * math.sin(a)), strong)
    for k in (0.3, 0.5, 0.7, 0.9):
        for i in range(n - 1):
            p, q = (np.array([x + k * long[j] * math.cos(angles[j]), y + k * long[j] * math.sin(angles[j])]) for j in (i, i + 1))
            m = (p + q) / 2 + (np.array([x, y]) - (p + q) / 2) * 0.16
            line(p, m, strong * 0.75)
            line(m, q, strong * 0.75)


TEAL = (30, 190, 170)


# the pictures ------------------------------------------------------------------------------


def oval(r, cx, cy, a, b, n=2.0):
    """How far outside an oval each point is, and how far around it."""
    dx, dy = r.x - cx, r.y - cy
    f = ((np.abs(dx) / a) ** n + (np.abs(dy) / b) ** n) ** (1 / n)
    far = np.hypot(dx, dy)
    return far * (1 - 1 / np.maximum(f, 1e-3)), np.arctan2(dy, dx) * (a + b) / 2


def bark_ring(r, d, s, wide, turn, z=5.0, tone=0.42, seed=1, plate=(24, 11)):
    """Plates of bark around something; where the outermost ones are missing it is ragged."""
    n = max(round(turn / plate[0]), 3)
    u = (s / turn + 0.5) * n
    u = np.where(u >= n, u - n, u) + 0.35 * noise(d / 11, s / 17, seed + 3)
    which, mid, gap = plates(u, d / plate[1], seed)
    crack = np.clip(gap / 0.15, 0, 1)
    grain = rough(s / 3.2, d / 12, seed + 4)
    keep = mid * plate[1] < wide + 7 * (which - 0.5)
    r.put((d > 0) & keep & (gap > 0.03), z - 0.09 * d + 4.5 * which + 2.6 * crack + 0.6 * grain, "bark",
          tone + 0.24 * (which - 0.5) - 0.3 * (1 - crack) + 0.11 * grain)


def hollow():
    """The start screen: a hole where a branch once was, 330 x 356."""
    r = Relief(330, 356, 3)
    d, s = oval(r, 165, 180, 104, 137, 2.7)
    d = d + 5 * rough(s / 45, s * 0, 8)
    turn = math.pi * 241
    r.put(d < 6, -7 + 0.0 * d, "hollow", 0.3 + 0.1 * rough(r.x / 4, r.y / 60, 5) + 0.05 * rough(r.x / 40, r.y / 40, 6))
    bark_ring(r, d - 9, s, 26 + 13 * noise(s / 60, s * 0 + 3, 2), turn, seed=11)
    # the lip: wood that has grown around the wound, fold over fold
    for at, thick, high, tone in ((3, 6, 9, 0.36), (11, 6.5, 12, 0.5)):
        q = (d - at - 2 * noise(s / 38, s * 0 + at, 4)) / (thick + 1.6 * noise(s / 27, s * 0 + at, 9))
        g = rough(s / 22, d / 1.5, 14 + at)
        r.put(np.abs(q) < 1, high * np.sqrt(np.clip(1 - q * q, 0, 1)) - 1 + 0.7 * g, "plank", tone + 0.16 * g)
    for line, thick in (
        (((2, 338), (30, 322), (62, 322), (96, 336), (150, 330), (196, 340)), (1, 5, 6, 5, 4, 1)),
        (((328, 318), (308, 304), (286, 314), (260, 314), (226, 332), (188, 332)), (1, 5, 6, 5, 4, 1)),
        (((14, 120), (34, 92), (46, 60), (78, 38), (112, 26)), (2, 4, 5, 5, 1)),
        (((322, 170), (300, 130), (296, 90), (262, 48)), (2, 4, 5, 1)),
        (((262, 48), (250, 60), (238, 58)), (3, 2, 1)),
        (((96, 336), (100, 346), (118, 352)), (4, 3, 1)),
    ):
        r.tube(line, thick, "bark", 9, 0.46)
    out = r.finish()
    web(out, 77, 78, 0.12, 1.5, 44, 4, 0.36)
    web(out, 250, 278, 3.3, 4.6, 32, 9, 0.3)
    for name, wide, x, y, how in (
        ("moss_bed", 92, 70, 350, {}), ("moss_bed_b", 84, 262, 348, {}), ("moss_pad", 70, 168, 352, {}),
        ("moss_tuft", 40, 118, 346, {}), ("moss_tuft", 34, 226, 350, {"flip": True}),
        ("moss_pad", 64, 48, 74, {"roll": 0.5}), ("moss_bed_b", 56, 88, 38, {"roll": 0.25}), ("moss_tuft", 30, 60, 62, {"roll": 0.5}),
        ("fern", 62, 42, 322, {}), ("lichen", 40, 288, 232, {"pitch": 0.7, "dim": 0.75}), ("lichen_b", 30, 294, 246, {"pitch": 0.7, "dim": 0.7}),
        ("lichen", 36, 214, 36, {"pitch": 0.6, "dim": 0.75}), ("lichen_b", 28, 45, 204, {"pitch": 0.7, "dim": 0.7}),
        ("cup_lichen", 30, 50, 270, {}), ("moss_stalk", 86, 30, 324, {}), ("moss_stalk", 70, 304, 306, {"flip": True}),
    ):
        lay(out, growth(name, wide, **how), x, y)
    for name, wide, x, y, how in (("glowcap", 48, 286, 332, {}), ("glowcap", 32, 246, 342, {"yaw": 1.4}), ("glowcap", 34, 86, 344, {"yaw": 2.2}),
                                  ("glowcap", 24, 292, 96, {"roll": -0.5}), ("mushrooms", 30, 138, 350, {})):
        if name == "glowcap":
            shimmer(out, x, y - wide * 0.5, wide * 1.25, TEAL, 0.42)
        lay(out, growth(name, wide, **how), x, y)
    return out


HOOKS = (84, 206, 328, 450, 578)
DROPS = (84, 92, 80, 90, 92)


def branch():
    """The branch the fruits hang from, 640 x 112. Twigs end at HOOKS, DROPS."""
    r = Relief(640, 112, 6)
    line = ((-20, 50), (90, 38), (220, 46), (350, 32), (480, 40), (590, 28), (670, 34))
    for i, (x, y) in enumerate(zip(HOOKS, DROPS)):
        side = -1 if i % 2 else 1
        r.tube(((x - 26 * side, 42), (x - 12 * side, 58), (x - 2 * side, 66), (x, y)), (5, 4, 3, 2.2), "bark", 2, 0.44)
        r.tube(((x - 12 * side, 58), (x + 8 * side, 62), (x + 24 * side, 72)), (2.6, 2, 0.8), "bark", 1, 0.4)
    r.tube(line, (24, 22, 20, 19, 16, 14, 13), "bark", 0, 0.44, bark=1.0)
    r.tube(((130, 34), (160, 18), (205, 12), (232, -4)), (9, 7, 6, 5), "bark", 4, 0.46, bark=0.5)
    r.tube(((520, 30), (500, 14), (470, 8), (452, -4)), (7, 6, 5, 4), "bark", 4, 0.46, bark=0.4)
    for x, y in ((392, 38), (268, 46)):  # where branches broke off
        r.dome(x, y, 9, 11, 5, "bark", 17, 0.4)
        r.dome(x + 1, y + 1, 5, 6.5, 1.5, "ring", 21, 0.45)
    out = r.finish()
    for name, wide, x, y, how in (
        ("moss_bed", 96, 52, 34, {}), ("moss_bed_b", 74, 118, 32, {}), ("moss_pad", 70, 300, 30, {}), ("moss_bed", 80, 348, 26, {}),
        ("moss_tuft", 32, 90, 30, {}), ("moss_tuft", 28, 330, 22, {}), ("moss_pad", 64, 562, 26, {}), ("moss_bed_b", 66, 616, 28, {}),
        ("lichen", 40, 196, 50, {"pitch": 0.6, "dim": 0.72}), ("lichen_b", 30, 440, 44, {"pitch": 0.6, "dim": 0.72}), ("lichen", 34, 520, 42, {"pitch": 0.6, "dim": 0.72}),
        ("fern", 50, 18, 32, {}), ("fern", 44, 420, 28, {"flip": True}),
        ("d_leaf", 26, 186, 82, {"roll": 0.6}), ("d_leaf", 24, 102, 84, {"roll": 2.4}), ("d_leaf", 24, 346, 82, {"roll": 2.6}),
        ("d_leaf", 26, 430, 84, {"roll": 0.7}), ("d_leaf", 24, 600, 84, {"roll": 2.5}),
        ("moss_stalk", 36, 380, 24, {}),
    ):
        lay(out, growth(name, wide, **how), x, y)
    for wide, x, y in ((26, 146, 33), (22, 484, 32), (20, 590, 24)):
        shimmer(out, x, y - 10, 30, TEAL, 0.4)
        lay(out, growth("glowcap", wide), x, y)
    return out


# width, height, and the window: its middle and half its size
FRUITS = ((60, 86, 29, 46, 18, 21), (71, 101, 34, 54, 22, 26), (82, 116, 40, 62, 26, 31))


def fruit(size, window):
    """A mango that hangs by its thick end. With a window it shows what is in it."""
    w, h, wx, wy, rx, ry = FRUITS[size]
    r = Relief(w, h, 20 + size)
    top, long = 7.0, h - 9.0
    t = np.clip((r.y - top) / long, 0, 1)
    half = (w / 2 - 3) * np.clip(np.sin(np.pi * np.clip(t, 0, 1) ** 0.82), 0, 1) ** 0.5 * (1.02 - 0.14 * t)
    mid = w / 2 + w * (0.05 * np.sin(np.pi * t) - 0.05)
    q = (r.x - mid) / np.maximum(half, 0.01)
    on = (np.abs(q) < 1) & (t > 0) & (t < 1)
    z = 0.42 * w * np.sqrt(np.clip(1 - q * q, 0, 1)) * np.sqrt(np.clip(np.sin(np.pi * np.clip(t, 0.02, 0.98) ** 0.85), 0, 1))
    # a few broad faces, and pale specks in the skin
    face = np.round(np.arcsin(np.clip(q, -1, 1)) / 0.62 + 2.2 * t) * 31 + np.round(t * 3.2 - 0.5 * q)
    face = _hash(np.floor(face), face * 0, 5) - 0.5
    which, _, gap = plates(r.x / 5.5, r.y / 5.5, 31 + size)
    down = t + 0.03 * noise(r.x / 5, r.y / 5, 3) + 0.05 * q * q
    tone = 0.55 + 0.07 * face + 0.05 * noise(r.x / 9, r.y / 7, 5) + np.where((which > 0.86) & (gap > 0.25), 0.24, 0) - 0.16 * np.clip(t - 0.75, 0, 1)
    r.put(on, z, "fruit", tone)
    r.put(on & (down < 0.25), z + 0.01, "blush", 0.9 - 3.2 * np.clip(0.25 - down, 0, 0.25))
    r.put(on & (down < 0.13), z + 0.02, "stem", 0.45 + 0.1 * noise(r.x / 2, r.y / 2, 8))
    r.tube(((w / 2, -3), (w / 2, 5), (w / 2 + 0.5, 12)), (2.4, 2.6, 4), "bark", w * 0.2, 0.42)
    if window:
        u = np.hypot((r.x - wx) / rx, (r.y - wy) / ry)
        deep = (u - 1) * (rx + ry) / 2 + 0.9 * noise(np.arctan2(r.y - wy, r.x - wx) * 5, u * 0, 6)
        r.z = np.where(deep < 5, -60, r.z)
        ring = np.clip(1 - ((deep - 2.6) / 3.4) ** 2, 0, 1)
        r.put((deep > -0.6) & (deep < 6) & on, 0.27 * w + 5 * np.sqrt(ring), "blush", 0.42 + 0.12 * noise(np.arctan2(r.y - wy, r.x - wx) * 9, u * 3, 9))
        r.put(deep <= 0, 3 + 0 * z, "hollow", 0.35 + 0 * z)
    return r.finish()


def glow(size):
    """The light around the chosen fruit."""
    w, h, *_ = FRUITS[size]
    y, x = np.mgrid[0:h + 48, 0:w + 48]
    k = np.clip(1.4 - np.hypot((x + 0.5 - w / 2 - 24) / (w / 2 + 4), (y + 0.5 - h / 2 - 24) / (h / 2 + 4)) * 0.95, 0, 1)
    k = np.round(k * 9 + 0.4 * ((x + y) % 2)) / 9
    out = np.zeros(k.shape + (4,), np.uint8)
    out[..., :3] = (255, 166, 66)
    out[..., 3] = np.clip(k * 0.62, 0, 1) * 255
    return out


def bud():
    """A world that is not there yet: a closed flower, 54 x 74."""
    r = Relief(54, 74, 41)
    for x, y, rx, ry, turn, z, tone in ((17, 42, 9, 25, 0.16, 1, 0.38), (37, 42, 9, 25, -0.16, 1, 0.34), (22, 43, 10, 27, 0.08, 4, 0.52),
                                        (33, 43, 9, 27, -0.1, 5, 0.46), (27, 45, 8, 26, 0.0, 8, 0.6)):
        r.dome(x, y, rx, ry, 9, "petal", z, tone, turn)
    r.dome(27, 66, 4, 6, 6, "petal", 12, 0.8)
    for x, turn, z in ((16, 0.5, 9), (38, -0.5, 9), (27, 0.0, 13)):
        r.dome(x, 21, 6.5, 14, 6, "leaf", z, 0.45, turn)
    r.tube(((27, -3), (27, 6), (27, 14)), (2.2, 2.6, 5), "bark", 14, 0.42)
    return r.finish()


# The game draws the bands of the saves on it with the same waves: see `Menu.WAVES`.
WAVES = ((2, 0.026, 0.9), (3, 0.021, 4.0), (5, 0.011, 2.2), (9, 0.005, 1.0))
SLICE_R = 140.0


def rings():
    """A slice of wood, 310 x 316, its middle in the middle."""
    r = Relief(310, 316, 9)
    dx, dy = r.x - 155, r.y - 158
    a = np.arctan2(dy, dx)
    wave = 1 + sum(k * np.sin(n * a + p) for n, k, p in WAVES)
    t = np.hypot(dx, dy) / (SLICE_R * wave)
    s = a * SLICE_R
    old = t + 0.012 * rough(a * 3 + 9, t * 5, 3)
    year = old * 27 + 0.8 * noise(old * 9, old * 0, 4)
    ring = np.abs((year % 1) - 0.5) * 2
    ray = rough(a * 26, t * 2, 7)
    heart = np.clip((0.52 - t) / 0.3, 0, 1)
    on = t < 0.93
    split = np.zeros(t.shape)
    for at, wide, lo, hi in ((-0.55, 0.05, 0.06, 0.9), (2.35, 0.035, 0.1, 0.72), (1.15, 0.022, 0.4, 0.9), (-2.4, 0.02, 0.5, 0.92)):
        off = np.abs(np.angle(np.exp(1j * (a - at - 0.06 * noise(t * 12, t * 0, 5)))))
        split = np.maximum(split, np.clip(1 - off / (wide * np.clip((t - lo) / (hi - lo), 0, 1) + 1e-6), 0, 1) * ((t > lo) & (t < hi)))
    r.put(on, 2 + 0.7 * ring + 0.35 * ray - 5 * np.clip(split * 2, 0, 1), "ring",
          0.5 + 0.13 * ring + 0.07 * ray - 0.24 * heart - 0.45 * np.clip(split * 2, 0, 1))
    bark_ring(r, (t - 0.925) * SLICE_R, s, 11, math.tau * SLICE_R, z=6, seed=21, plate=(20, 8))
    r.tube(((36, 206), (28, 238), (44, 268), (60, 306)), (4, 6, 5, 1), "bark", 8, 0.45)
    out = r.finish()
    for name, wide, x, y, how in (
        ("moss_bed", 90, 96, 308, {}), ("moss_bed_b", 78, 176, 314, {}), ("moss_pad", 60, 236, 298, {"roll": 0.5}),
        ("moss_tuft", 34, 62, 300, {}), ("moss_tuft", 30, 206, 312, {}), ("fern", 50, 44, 290, {}),
        ("moss_pad", 54, 74, 62, {"roll": 0.6}), ("moss_tuft", 26, 94, 48, {"roll": 0.4}), ("lichen", 36, 232, 50, {"pitch": 0.6, "roll": -0.5, "dim": 0.75}), ("lichen_b", 28, 24, 134, {"pitch": 0.6, "roll": 1.2, "dim": 0.75}),
        ("cup_lichen", 26, 250, 282, {}),
    ):
        lay(out, growth(name, wide, **how), x, y)
    for wide, x, y in ((38, 132, 314), (26, 216, 306), (22, 38, 262)):
        shimmer(out, x, y - wide * 0.5, wide * 1.2, TEAL, 0.4)
        lay(out, growth("glowcap", wide), x, y)
    return out


def board(w, h, seed=1, webs=("left",)):
    """Dark leather with a seam, rivets and copper corners."""
    r = Relief(w, h, seed)
    d = np.minimum.reduce([r.x - 3, w - 3 - r.x, r.y - 3, h - 3 - r.y])
    corner = np.minimum(r.x, w - r.x) + np.minimum(r.y, h - r.y)
    d = np.minimum(d, (corner - 13) * 0.7) + 1.7 * rough(r.x / 26, r.y / 26, seed) + 0.7 * noise(r.x / 6, r.y / 6, seed + 3)
    bump = rough(r.x / 34, r.y / 22, seed + 5)
    pore = noise(r.x / 1.7, r.y / 1.7, seed + 6)
    fold = np.exp(-((d - 7) / 2.0) ** 2)
    edge = np.clip(d / 4, 0, 1)
    r.put(d > 0, 5 * np.sqrt(1 - (1 - edge) ** 2) - 1.5 * fold + 0.7 * bump + 0.16 * pore, "leather",
          0.27 + 0.05 * bump + 0.03 * pore - 0.06 * fold + 0.17 * np.clip(1 - np.abs(d - 2.2) / 2, 0, 1))
    # stitches, each its own way a little
    for flip, long, across in ((0, w, h), (1, h, w)):
        for at in np.arange(19, long - 16, 7.3):
            for side in (7.5, across - 7.5):
                x, y = at + r.rng.uniform(-0.5, 0.5), side + r.rng.uniform(-0.6, 0.6)
                x, y = (y, x) if flip else (x, y)
                r.dome(x, y, 2.6, 1.15, 1.6, "thread", 4.4, 0.45, (math.pi / 2 if flip else 0) + r.rng.uniform(-0.25, 0.25))
    for x, sx in ((9, 1), (w - 9, -1)):
        for y, sy in ((9, 1), (h - 9, -1)):
            on = (np.abs(r.x - x) + np.abs(r.y - y) < 12 + 0.8 * noise(r.x / 3, r.y / 3, seed)) & (sx * (r.x - x) > -6.5) & (sy * (r.y - y) > -6.5)
            r.put(on, 5.6 + 0.3 * pore, "copper", 0.36 + 0.1 * noise(r.x / 3, r.y / 5, seed + 9))
            r.rivet(x, y, 2.7, 6)
    out = r.finish()
    if "left" in webs:
        web(out, 13, 13, 0.05, 1.5, 34, seed, 0.3)
    if "right" in webs:
        web(out, w - 13, 13, 1.65, 3.1, 38, seed + 1, 0.3)
    return out


TAGS = (24, 92, 118, 160)
KINDS = 4
SLOT = (192, 21)


def tag(w, h, kind, on):
    """A sign cut from a plank, each a little different."""
    r = Relief(w, h, 50 + kind + w)
    seed = 60 + 5 * kind + w
    end = (3.0, 7.0, 4.5, 8.0)[kind] if w > 30 else 3.0
    v = np.abs(r.y - h / 2) / (h / 2)
    # the ends: straight, pointed, notched, broken
    left = {0: 0 * v, 1: end * v**1.5, 2: end * np.clip(1 - 2.2 * v, 0, 1), 3: 3 + 3 * noise(r.y / 2.2, v * 0, seed)}[kind if w > 30 else 0]
    right = {0: 0 * v, 1: end * v**1.5, 2: end * np.clip(1 - 2.2 * v, 0, 1), 3: end * (r.y / h)}[kind if w > 30 else 0]
    d = np.minimum.reduce([r.x - 2 - left, w - 2 - right - r.x, r.y - 2 - 1.2 * noise(r.x / 16, v * 0, seed + 1),
                           h - 2 - r.y - 1.2 * noise(r.x / 13, v * 0, seed + 2)])
    grain = rough(r.x / 26, r.y / 1.7 + 1.5 * noise(r.x / 30, r.y / 9, seed), seed + 3)
    knot = np.hypot((r.x - w * (0.2 + 0.18 * kind)) / 5, (r.y - h * 0.62) / 2.6)
    grain = grain + 0.7 * np.exp(-knot**2) * np.cos(knot * 6)
    edge = np.clip(d / 2.6, 0, 1)
    r.put(d > 0, 4 * np.sqrt(1 - (1 - edge) ** 2) + 0.55 * grain, "plank", (0.42 if on else 0.24) + 0.09 * grain - 0.08 * np.clip(-grain - 0.35, 0, 1))
    if w > 30:
        for x in (11, w - 12):
            r.dome(x, h / 2 - 1, 2.6, 2.6, 0.6, "copper", 4.2, 0.45)
            r.dome(x, h / 2 - 1, 1.4, 1.4, 0.2, "hollow", 5, 0.0)
    out = r.finish(outline=False)
    solid = out[..., 3] > 0
    out = ink(np.pad(out, ((1, 1), (1, 1), (0, 0))))
    if on:  # a lit edge
        inner = np.pad(solid, 1)
        full = out[..., 3] > 0
        out[full & ~inner] = (255, 216, 138, 255)
    return out


def slot(on):
    """A groove to write in."""
    w, h = SLOT
    r = Relief(w, h, 77)
    d = np.minimum.reduce([r.x - 1.5, w - 1.5 - r.x, r.y - 1.5, h - 1.5 - r.y]) + 0.6 * noise(r.x / 9, r.y / 9, 5)
    grain = rough(r.x / 24, r.y / 1.8, 8)
    r.put(d > 0, 4 * np.clip(d / 1.6, 0, 1) - 6 * np.clip((d - 2) / 1.6, 0, 1) + 0.3 * grain, "plank", np.where(d > 3, 0.2 if on else 0.08, 0.5) + 0.05 * grain)
    return ink(np.pad(r.finish(outline=False), ((1, 1), (1, 1), (0, 0))))


def tags():
    """All tags in one picture: a row for each width and kind, the lit one on the right; the
    two grooves below them."""
    out = np.zeros((26 * (len(TAGS) * KINDS + 1), 400, 4), np.uint8)
    for i, w in enumerate(TAGS):
        for kind in range(KINDS):
            for on in (0, 1):
                im = tag(w, 20, kind, on)
                y = 26 * (i * KINDS + kind)
                out[y:y + im.shape[0], 200 * on:200 * on + im.shape[1]] = im
    for on in (0, 1):
        im = slot(on)
        y = 26 * len(TAGS) * KINDS
        out[y:y + im.shape[0], 200 * on:200 * on + im.shape[1]] = im
    return out


PICTURES = {
    "hollow": hollow, "branch": branch, "rings": rings, "bud": bud, "tags": tags,
    "board_new": lambda: board(240, 186, 5, ("left", "right")),
    "board_name": lambda: board(240, 140, 8),
    "board_drop": lambda: board(288, 142, 12, ("right",)),
    "board_world": lambda: board(612, 112, 15, ("right",)),
    "board_save": lambda: board(292, 98, 19, ("right",)),
    "board_wait": lambda: board(260, 52, 23, ()),
}
for i in range(3):
    PICTURES[f"fruit_{i}"] = lambda i=i: fruit(i, False)
    PICTURES[f"fruit_{i}_open"] = lambda i=i: fruit(i, True)
    PICTURES[f"glow_{i}"] = lambda i=i: glow(i)


if __name__ == "__main__":
    for name in sys.argv[1:] or PICTURES:
        im = Image.fromarray(PICTURES[name]())
        save(im, "menu/" + name)
        print(name, im.size)
