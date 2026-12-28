"""Everything that grows and lies on the bark. Run it to write godot/models/growths/*.glb:

    python3 tools/slice/growths.py [contact sheet.png]

Metres, y away from the bark, the origin on it; a little of each goes into the ground.
"""
import math
import sys

import numpy as np

import glb
from paint import Painter, cells, unit, vec

UP = vec([0, 1, 0])
MADE = []


# Texels per metre: 6 cm for what stands and lies on the bark; moss and lichen, which are
# the ground itself, have 15 cm, as large as those of the bark.
FINE = 16.5
COARSE = 6.7


def growth(rate=FINE, seed=1, deep=0.4):
    def add(f):
        def make():
            p = Painter(rate, seed, deep)
            f(p)
            return p.mesh()
        MADE.append((f.__name__, make))
        return make
    return add


def way(a, up=0.0):
    """A direction: `a` round, `up` above the ground."""
    return vec([math.sin(a) * math.cos(up), math.sin(up), math.cos(a) * math.cos(up)])


def splinter(p, at, d, long, wide, mats=("wood", "pale"), tone=0.55):
    """A split of wood: three-sided, dark at its foot and pale at its tip."""
    at, d = vec(at), unit(d)
    side = unit(np.cross(d, way(p.rand(0, 6))))
    other = np.cross(d, side)
    ring = [(1.0, 0.0), (-0.35, 0.75), (-0.55, -0.6)]
    k = p.rand(0.35, 0.5)

    def at_(t, w):
        return [at + d * long * t + (side * a + other * b * 0.6) * wide * w for a, b in ring]

    p.skin(mats[0], [at_(-0.12, 1.0), at_(k, 0.85)], caps=(False, False), tone=tone)
    p.skin(mats[1], [at_(k, 0.85), [at + d * long + side * wide * 0.3]], caps=(False, False), tone=tone)


def broken(p, a, b, r, sides=6):
    """A stick from a to b with a pale break at its end."""
    a, b = vec(a), vec(b)
    d = unit(b - a)
    p.limb("wood", a, b, r, r * 0.85, sides, caps=(True, False), tone=0.42)
    u = unit(np.cross(d, UP if abs(d[1]) < 0.9 else vec([1, 0, 0])))
    w = np.cross(d, u)
    ring = [b + 0.85 * r * (u * math.cos(t) + w * math.sin(t)) for t in (math.tau * (k + 0.5) / sides for k in range(sides))]
    tips = [q + d * r * p.rand(0.2, 1.6) for q in ring]
    mid = b + d * r * 0.4
    for i in range(sides):
        j = (i + 1) % sides
        for f in ([ring[i], ring[j], tips[i]], [tips[i], ring[j], mid], [ring[j], ring[i], tips[i]]):
            n = np.cross(f[1] - f[0], f[2] - f[0])
            if n @ (np.mean(f, 0) - (b - d * r)) < 0:
                f = f[::-1]
            p.face("pale", f, grain=d, tone=0.62)


def cap(p, mat, at, r, high, lean=(0, 0), sides=8, tone=0.55, under="pale", dots=0, glow=None, gills=None, plain=False):
    """A mushroom's cap on a stalk that ends at `at`; a plain one has fewer faces."""
    at = vec(at)

    def ring(k, y):
        out = []
        for i in range(sides):
            a = math.tau * (i + 0.5) / sides
            q = vec([math.sin(a) * r * k, 0, math.cos(a) * r * k])
            out.append(at + q + [0, y + lean[0] * q[0] + lean[1] * q[2], 0])
        return out

    def spots(q):
        # light on top, dark toward the rim, and mottled
        return 1.9 * np.clip((q[..., 1] - at[1]) / high, 0, 1) - 1.0 + 1.5 * cells(q * p.rate / 1.4 + 31, p.seed + 9)

    rim = ring(1.0, 0.0)
    rows = [ring(0.92, -0.12 * high), rim, ring(0.78, 0.55 * high), ring(0.42, 0.9 * high), [at + [0, high, 0]]]
    if plain:
        p.skin(mat, [rim, ring(0.66, 0.68 * high), rows[-1]], caps=(False, False), tone=tone, marks=spots)
        rows[0] = rim
    else:
        p.skin(mat, rows[1:], caps=(False, False), tone=tone, marks=spots)
        p.skin(mat, rows[:2], caps=(False, False), tone=tone - 0.22)
    inner = ring(0.2, 0.12 * high)
    n = sides
    for i in range(n):
        j = (i + 1) % n
        f = [rows[0][j], rows[0][i], at + [0, 0.12 * high, 0]] if plain else [rows[0][j], rows[0][i], inner[i], inner[j]]
        p.face(under, f, grain=f[-1] - f[0], tone=0.36, glow=gills if gills and i % 2 else None)
    for i in range(dots):
        a, t = p.rand(0, 6.28), p.rand(0.35, 0.72)
        q = vec([math.sin(a) * r * t, 0, math.cos(a) * r * t])
        y = high * (0.98 - 0.85 * t ** 2.2) + lean[0] * q[0] + lean[1] * q[2]
        s = r * p.rand(0.09, 0.15)
        if plain:
            y += high * ((1 - 0.485 * t if t < 0.66 else 2 * (1 - t)) - (0.98 - 0.85 * t ** 2.2))
            q = at + q + [0, y + 0.012, 0]
            p.face("mush", [q + way(-b) * s * 1.2 for b in (0, 1.57, 3.14, 4.71)][::-1], tone=0.95, glow=glow)
            continue
        p.blob("mush", at + q + [0, y, 0], [s, s * 0.55, s], 5, 2, 0, tone=0.95, glow=glow)


def shroom(p, at, high, r, mat, lean, **how):
    """A mushroom with a crooked stalk."""
    at = vec(at)
    top = at + [lean[0] * high, high, lean[1] * high]
    mid = at + [lean[0] * high * 0.25 + 0.04 * high, high * 0.5, lean[1] * high * 0.2]
    w = r * p.rand(0.22, 0.3)
    if how.get("plain"):
        p.tube("mush", [at - [0, 0.05, 0], top + [0, 0.02, 0]], [w * 1.3, w * 0.8], 4, caps=(False, False), tone=0.62)
    else:
        p.tube("mush", [at - [0, 0.05, 0], mid, top + [0, 0.02, 0]], [w * 1.35, w * 0.9, w * 0.8], 6, caps=(False, False),
               tone=0.62)
    cap(p, mat, top, r, r * p.rand(0.62, 0.8), (-lean[0] * 0.6, -lean[1] * 0.6), **how)


def frond(p, mat, at, a, long, up=0.9, wide=0.2, tone=0.5, parts=3, bow=0.18):
    d = way(a, up)
    p.leaf(mat, at, vec(at) + d * long, wide, up=way(a + math.pi, math.pi / 2 - up), parts=parts, bow=bow, tone=tone)


# what cards are cut out as: x across from 0 to 1, y up from 0 to 1, and the size in texels


def as_leaf(x, y, wide, high):
    return (np.abs(x - 0.5) * 2 <= np.sin(np.pi * np.clip(y, 0, 1) ** 0.75) ** 0.8 + 0.12) & (y >= 0) & (y <= 1)


def as_blades(seed, low=0.35):
    """Blades of different heights side by side, one texel wide."""
    def shape(x, y, wide, high):
        n = max(round(wide), 1)
        i = np.floor(np.clip(x, 0, 0.9999) * n)
        k = np.modf(np.abs(np.sin(i * 12.9898 + seed * 78.233) * 43758.5453))[0]
        # one of two blades is short
        top = np.where((i + seed) % 2 < 1, 0.72 + 0.28 * k, low + 0.3 * k)
        return (x >= 0) & (x < 1) & (y >= -0.2) & (y < top)
    return shape


def as_frond(x, y, wide, high):
    """A rib with leaflets on both sides, a gap between each two."""
    off = np.abs(x - 0.5) * wide
    row = np.floor((y * high - 0.45 * off) / 1.0)
    reach = 0.5 * wide * np.clip(np.sin(np.pi * np.clip(0.12 + 0.88 * y, 0, 1)) * 1.25, 0, 1)
    return (y >= 0) & (y <= 1) & ((off <= 0.6) | ((row % 2 == 0) & (off <= reach)))


def as_spray(x, y, wide, high):
    """A twig with small leaves, two texels each."""
    off = (x - 0.5) * wide
    row = np.floor(y * high / 2)
    side = np.where(row % 2 == 0, 1, -1)
    reach = 0.5 * wide * np.sin(np.pi * np.clip(0.1 + 0.8 * y, 0, 1))
    return (y >= 0) & (y <= 1) & ((np.abs(off) <= 0.5) | ((off * side > 0) & (np.abs(off) <= reach)) | (np.abs(off) < 0.45 * reach))


def as_fan(seed, lobes=3):
    """A fan that opens from the middle of its foot, its rim in lobes."""
    def shape(x, y, wide, high):
        a = np.arctan2((x - 0.5) * wide, np.maximum(y, 0) * high + 1e-6)
        far = np.hypot((x - 0.5) * wide, y * high)
        most = min(wide / 2, high)
        return (y >= -0.1) & (far <= most * (0.86 + 0.16 * np.cos(lobes * 2 * a + seed)))
    return shape


# wood, bark and what comes out of it ---------------------------------------------------


@growth(seed=3)
def twig(p):
    broken(p, [-0.05, 0.05, 0.5], [0.03, 0.13, -0.32], 0.055)
    broken(p, [0.0, 0.1, 0.1], [0.34, 0.2, -0.24], 0.036, 5)
    p.limb("wood", [0.02, 0.1, -0.1], [-0.2, 0.3, -0.3], 0.03, 0.012, 4, tone=0.45)
    p.leaf("leaf", [-0.2, 0.29, -0.3], [-0.42, 0.34, -0.42], 0.085, tone=0.55, parts=2)


@growth(seed=9)
def twig_long(p):
    p.tube("wood", [[-0.75, 0.02, 0.1], [-0.2, 0.14, 0.01], [0.62, 0.2, 0.02]], [0.06, 0.072, 0.05], 5, tone=0.42, caps=(True, False))
    broken(p, [0.6, 0.195, 0.015], [0.78, 0.24, 0.05], 0.05, 5)
    p.tube("wood", [[-0.25, 0.13, 0.02], [-0.05, 0.36, 0.16], [0.12, 0.44, 0.36]], [0.038, 0.03, 0.012], 4, tone=0.45, caps=(False, False))
    p.tube("wood", [[0.25, 0.14, -0.02], [0.42, 0.25, -0.3]], [0.034, 0.012], 4, tone=0.45, caps=(False, False))
    p.leaf("leaf", [0.12, 0.43, 0.36], [0.2, 0.5, 0.6], 0.09, tone=0.5, parts=1)
    p.leaf("leaf", [0.42, 0.24, -0.3], [0.6, 0.28, -0.46], 0.08, tone=0.6, parts=1)


def plate(p, at, wide, long, turn, lift, thick, mat="bark", tone=0.5):
    """A plate of bark that has come up along one side: grain along z."""
    at = vec(at)
    c, s = math.cos(turn), math.sin(turn)
    rows = 3
    top, low = [], []
    for i in range(rows + 1):
        t = i / rows
        x = wide * (t - 0.5)
        y = lift * t ** 1.6 + 0.02
        z0, z1 = -long / 2 * (1 - 0.22 * p.rand()), long / 2 * (1 - 0.22 * p.rand())
        row = [vec([x, y + thick, z0]), vec([x, y + thick * 1.1, z1])]
        top.append([at + [c * q[0] + s * q[2], q[1], -s * q[0] + c * q[2]] for q in row])
        low.append([q - [0, thick, 0] for q in top[-1]])
    g = vec([s, 0, c])
    for i in range(rows):
        p.face(mat, [top[i][0], top[i][1], top[i + 1][1], top[i + 1][0]], grain=g, tone=tone + 0.04 * i)
        p.face("wood", [low[i][1], low[i][0], low[i + 1][0], low[i + 1][1]], grain=g, tone=0.55)
        p.face("pale", [top[i][1], low[i][1], low[i + 1][1], top[i + 1][1]], grain=g, tone=0.25)
        p.face("pale", [low[i][0], top[i][0], top[i + 1][0], low[i + 1][0]], grain=g, tone=0.25)
    p.face("pale", [top[-1][0], top[-1][1], low[-1][1], low[-1][0]], grain=g, tone=0.4)
    p.face(mat, [top[0][1], top[0][0], low[0][0], low[0][1]], grain=g, tone=0.3)


@growth(seed=4)
def bark_flake(p):
    plate(p, [0, 0.0, 0], 0.62, 1.0, 0.2, 0.3, 0.07)
    plate(p, [-0.16, 0.05, 0.12], 0.4, 0.62, 0.05, 0.16, 0.06, tone=0.62)


@growth(seed=14)
def bark_flake_b(p):
    plate(p, [0.05, 0.0, -0.1], 0.5, 0.8, -0.35, 0.42, 0.07, tone=0.45)
    plate(p, [-0.28, 0.0, 0.24], 0.42, 0.55, 0.5, 0.12, 0.06, tone=0.58)


@growth(seed=6)
def bast(p):
    # the bark has split open, and pale fibres curl out
    for s in (-1, 1):
        ring = [[s * 0.1, -0.05, -0.55], [s * 0.36, -0.05, -0.3], [s * 0.4, -0.05, 0.2], [s * 0.14, -0.05, 0.55], [s * 0.22, -0.05, 0]]
        p.chunk("bark", ring if s < 0 else ring[::-1], 0.2, 0.7, (-s * 0.25, 0), tone=0.55)
    p.face("wood", [[-0.2, 0.03, -0.45], [-0.2, 0.03, 0.45], [0.2, 0.03, 0.45], [0.2, 0.03, -0.45]], grain=(0, 0, 1), tone=0.2)
    for i in range(7):
        x = -0.13 + 0.26 * i / 6
        z = p.rand(-0.35, -0.1)
        out = (x * 2.2, p.rand(0.18, 0.42), p.rand(0.45, 0.75))
        a = vec([x, 0.02, z])
        m = vec([x * 1.2, 0.11 + 0.1 * p.rand(), z + 0.35])
        e = vec([x + out[0] * 0.5, out[1], z + out[2]])
        w = p.rand(0.034, 0.05)
        p.tube("pale", [a, m, e], [w, w * 0.9, 0], 3, tip=True, caps=(False, False), tone=p.rand(0.42, 0.7))


@growth(seed=8)
def heartwood(p):
    # splinters stand in a crack in the bark
    for s in (-1, 1):
        ring = [[s * 0.06, -0.06, -0.62], [s * 0.3, -0.06, -0.28], [s * 0.28, -0.06, 0.25], [s * 0.06, -0.06, 0.6], [s * 0.13, -0.06, 0]]
        p.chunk("bark", ring if s < 0 else ring[::-1], 0.16, 0.72, (-s * 0.3, 0), tone=0.42)
    for z, x, long, wide in ((-0.32, 0.02, 0.62, 0.07), (-0.14, -0.03, 1.02, 0.1), (0.05, 0.04, 1.32, 0.12),
                             (0.2, -0.05, 0.86, 0.1), (0.38, 0.02, 0.55, 0.08), (-0.02, 0.1, 0.6, 0.07)):
        splinter(p, [x, -0.02, z], [p.rand(-0.22, 0.22), 1, p.rand(-0.1, 0.1) + z * 0.55], long, wide)


@growth(seed=5)
def sapling(p):
    top = [[0, -0.08, 0], [0.07, 0.45, 0.03], [-0.03, 1.0, 0.05], [0.03, 1.55, 0.02]]
    p.tube("wood", top, [0.105, 0.066, 0.048, 0.018], 5, tone=0.45, caps=(False, False))
    for a in (0.4, 2.5, 4.6):
        p.tube("wood", [[0, 0.12, 0], way(a) * 0.36 - [0, 0.05, 0]], [0.06, 0], 4, tip=True, tone=0.35, caps=(False, False))
    for y, a, long, many in ((0.62, 0.6, 0.45, 4), (0.86, 3.4, 0.5, 4), (1.12, 1.9, 0.4, 4), (1.3, 5.0, 0.34, 3), (1.5, 0.4, 0.1, 3)):
        i = min(int(np.searchsorted([q[1] for q in top], y)) - 1, 2)
        t = (y - top[i][1]) / (top[i + 1][1] - top[i][1])
        at = vec(top[i]) * (1 - t) + vec(top[i + 1]) * t
        e = at + way(a, 0.6) * long
        p.limb("wood", at, e, 0.03, 0.012, 3, tone=0.5, caps=(False, False))
        # sprays of leaves, one over another
        for da, l, t, up in ((-0.75, 0.5, 0.75, 0.05), (0.75, 0.5, 0.75, 0.1), (0.0, 0.56, 0.9, 0.35), (0.3, 0.42, 0.6, 0.8))[:many]:
            d = way(a + da, up)
            side = way(a + da + math.pi / 2) * 0.42
            q = at + (e - at) * t
            droop = q + d * l * 0.55, q + d * l + [0, -0.1, 0]
            p.strip("leaf", [q, *droop], [side, side, side], as_spray, tone=p.rand(0.45, 0.68))


def sprout(p, at, lean, high, pairs, tone):
    """A little stem with leaves in pairs, each larger than the one above."""
    at = vec(at)
    top = at + lean + [0, high, 0]
    mid = (at + top) / 2 + vec(lean) * -0.25
    p.tube("leaf", [at - [0, 0.05, 0], mid, top], [0.028, 0.022, 0.014], 4, tone=0.4, caps=(False, False))
    for k in range(pairs):
        t = 1 - 0.42 * k / max(pairs - 1, 1)
        q = mid + (top - mid) * (2 * t - 1) if t > 0.5 else mid
        for s in (0, math.pi):
            a = 1.1 * k + s + 0.3
            long = 0.19 + 0.05 * k
            p.leaf("leaf", q, q + way(a, 0.55 - 0.2 * k) * long, 0.075 + 0.012 * k, bow=0.2, parts=2, vein=False, tone=tone + 0.08 * (k == 0))


@growth(seed=51)
def seedling(p):
    p.sway = lambda q: 0.04 * max(q[1], 0)
    sprout(p, [0, 0, 0], vec([0.06, 0, 0.02]), 0.5, 3, 0.62)
    sprout(p, [0.22, 0, 0.12], vec([0.03, 0, 0.05]), 0.26, 1, 0.78)


@growth(seed=52)
def seedling_b(p):
    p.sway = lambda q: 0.04 * max(q[1], 0)
    sprout(p, [0, 0, 0], vec([0.02, 0, 0.05]), 0.32, 2, 0.74)
    sprout(p, [-0.2, 0, 0.1], vec([-0.04, 0, 0.02]), 0.2, 1, 0.82)
    sprout(p, [0.12, 0, -0.2], vec([0.05, 0, -0.03]), 0.42, 2, 0.6)


@growth(seed=53)
def stuck_seed(p):
    # it hit the bark point first; its husk has split, and it still has its tuft of hair
    d = unit(vec([0.22, 1, 0.1]))
    p.tube("wood", [d * -0.08, d * 0.06, d * 0.2, d * 0.34, d * 0.42], [0.03, 0.105, 0.125, 0.075, 0.03], 6, tone=0.5)
    p.tube("sap", [d * 0.1, d * 0.14], [0.127, 0.13], 6, tone=0.55, caps=(False, False))
    p.sway = lambda q: 0.07 * max(q[1] - 0.4, 0)
    for i in range(6):
        a = math.tau * i / 6
        p.tube("silk", [d * 0.41, d * 0.56 + way(a) * 0.09, d * 0.66 + way(a, 0.1) * 0.24], [0.014, 0.011, 0.003], 3, tone=0.72, caps=(False, False))
    p.sway = lambda q: 0.0
    for a, w in ((0.6, 0.2), (2.6, 0.26), (4.4, 0.17)):  # bark it threw up
        splinter(p, way(a) * 0.14, way(a, 0.5), w, 0.05, mats=("bark", "pale"))


@growth(seed=7)
def resin_drop(p):
    # it ran down over itself and set
    p.tube("amber", [[0, -0.05, 0], [0.0, 0.13, 0], [-0.01, 0.35, 0.01], [0.02, 0.52, 0.01], [0.11, 0.61, 0.04]],
           [0.25, 0.28, 0.18, 0.07, 0], 6, tone=0.42, tip=True, caps=(False, False))
    for x, z, r, h in ((0.3, 0.14, 0.15, 0.22), (-0.24, 0.22, 0.13, 0.16), (0.12, -0.28, 0.14, 0.18)):
        p.tube("amber", [[x, -0.04, z], [x, h * 0.45, z], [x * 0.94, h, z * 0.94]], [r, r * 1.05, 0], 5, tip=True, tone=0.5, caps=(False, False))
    p.face("amber", [[-0.13, 0.15, 0.245], [-0.06, 0.13, 0.26], [-0.055, 0.28, 0.235], [-0.11, 0.3, 0.21]], glow="FFE6A0")


@growth(seed=17, rate=39)
def amber(p):
    ring = [[0.2, 0, 0.02], [0.1, 0, -0.17], [-0.12, 0, -0.16], [-0.21, 0, 0.03], [-0.08, 0, 0.17], [0.12, 0, 0.15]]
    low = [vec(q) * [0.75, 1, 0.75] - [0, 0.05, 0] for q in ring]
    mid = [vec(q) + [0, 0.1 + 0.03 * (i % 2), 0] for i, q in enumerate(ring)]
    top = [vec(q) * [0.55, 1, 0.5] + [0.02, 0.25 + 0.03 * (i % 3), 0] for i, q in enumerate(ring)]

    def fly(q):  # something was caught in it
        d = np.hypot((q[..., 0] - 0.02) * 1.0, (q[..., 2] - 0.0) * 1.8)
        return np.where(d < 0.06, -2.6, 0.0) + np.where(np.abs(np.abs(q[..., 0]) - np.abs(q[..., 2]) * 1.6 - 0.02) < 0.014, -1.6, 0)

    p.skin("amber", [low, mid, top], caps=(False, False), tone=0.42)
    p.face("amber", top, tone=0.55, grain=(1, 0, 0), marks=fly)
    p.face("amber", [mid[4] * [1, 1, 1.02] + [0.02, 0.02, 0], mid[5] * [0.6, 1, 1.03] + [0, 0.0, 0], top[4] * [0.6, 1, 1.12] - [0, 0.03, 0]],
           glow="FFE6A0")


@growth(seed=10)
def sap_blister(p):
    ring = p.outline(0.42, 0.5, 8, 0.12, (0, -0.06, 0))
    mid = [q * [0.86, 1, 0.86] + [0, 0.24, 0] for q in ring]
    lip = [q * [0.46, 1, 0.52] + [0, 0.4, 0] for q in ring]
    low = [q * [0.36, 1, 0.42] + [0, 0.3, 0] for q in ring]
    p.skin("bark", [ring, mid, lip], caps=(False, False), tone=0.5)
    p.skin("wood", [lip, low], caps=(False, False), tone=0.35)
    p.blob("sap", [0, 0.29, 0], [0.2, 0.18, 0.23], 7, 3, tone=0.62)
    p.tube("sap", [[0.1, 0.38, 0.12], [0.24, 0.31, 0.26], [0.36, -0.02, 0.4]], [0.05, 0.06, 0.085], 4, tone=0.6, caps=(False, False))
    p.blob("sap", [-0.05, 0.43, 0.06], [0.05, 0.03, 0.055], 4, 2, glow="FFECAC")


@growth(seed=12)
def mineral(p):
    ring = p.outline(0.34, 0.3, 7, 0.15, (0, -0.05, 0))
    p.chunk("stone", ring, 0.17, 0.72, tone=0.45, side_tone=0.3)
    for x, z, h, r, dx, dz in ((0.0, 0.02, 0.56, 0.11, 0.1, -0.05), (0.17, -0.06, 0.36, 0.09, 0.45, -0.2), (-0.16, 0.0, 0.42, 0.09, -0.4, -0.15),
                              (0.03, 0.19, 0.32, 0.085, 0.05, 0.5)):
        d = unit([dx, 1, dz])
        a = vec([x, 0.02, z])
        u = unit(np.cross(d, [0, 0, 1]))
        w = np.cross(u, d)
        t0 = p.rand(0, 1)

        def at(t, k):
            return [a + d * h * t + r * k * (u * math.cos(b) + w * math.sin(b)) for b in (-(t0 + math.tau * i / 5) for i in range(5))]

        p.skin("stone", [at(0, 0.8), at(0.68, 1.0)], caps=(False, False), tone=0.58)
        p.skin("frost", [at(0.68, 1.0), [a + d * h + u * r * 0.3]], caps=(False, False), tone=0.72)


@growth(seed=13)
def shelf_fungus(p):
    # on the stub of a dead shoot
    p.tube("wood", [[0, -0.1, 0], [0.03, 0.45, 0.02], [-0.02, 0.95, 0.0]], [0.2, 0.15, 0.12], 5, tone=0.36, caps=(False, False), rough=0.08)
    broken(p, [-0.02, 0.92, 0], [-0.03, 1.02, 0], 0.125, 5)
    for y, a, r in ((0.28, 0.3, 0.38), (0.54, 2.2, 0.32), (0.76, 0.0, 0.28), (0.86, 3.6, 0.2)):
        at = vec([0.02, y, 0.01])
        n = 4
        lift = [at + way(a + 1.25 * (2 * i / n - 1)) * r * (1 - 0.14 * abs(2 * i / n - 1) ** 3) + [0, 0.05, 0] for i in range(n + 1)]
        top, low = at + [0, 0.13, 0], at - [0, 0.08, 0]
        inner = [top + (q - top) * [0.6, 0.45, 0.6] for q in lift]
        for i in range(n):
            p.face("coral", [top, inner[i], inner[i + 1]], grain=way(a + 1.57), tone=0.3)
            p.face("sap", [inner[i], lift[i], lift[i + 1], inner[i + 1]], grain=way(a + 1.57), tone=0.6)
            p.face("mush", [low, lift[i + 1], lift[i]], grain=lift[i] - low, tone=0.8)


# moss ------------------------------------------------------------------------------------


def mound(p, at, wide, long, high, sides=8, tone=0.5, tip=0.0):
    """One pillow of moss, steep at its foot and round on top."""
    at = vec(at)
    turn = p.rand(0, 1)
    edge = [1 + p.rand(-0.12, 0.12) for _ in range(sides)]
    rings = []
    for k, y in ((1.0, -0.15), (0.98, 0.28), (0.76, 0.72), (0.4, 0.95)):
        rings.append([at + [wide * k * e * math.sin(turn + a), high * y * (p.rand(0.9, 1.1) if y > 0 else 1) + tip * k * math.sin(a),
                            long * k * e * math.cos(turn + a)]
                      for e, a in zip(edge, (math.tau * i / sides for i in range(sides)))])
    p.foot = (at[1], at[1] + high * 0.8, 2.0)
    p.skin("moss", rings + [[at + [0, high, 0]]], caps=(False, False), tone=tone)
    p.foot = None


def fringe(p, at, wide, long, high, count, tall=0.45, seed=0):
    """Tufts that hang over the foot of a mound, and stand on top of it, cut out of cards."""
    at = vec(at)
    for i in range(count):
        a = math.tau * (i + p.rand(-0.25, 0.25)) / count
        out = way(a) * [wide, 1, long]
        side = way(a + math.pi / 2) * p.rand(0.6, 0.8)
        q = at + out * 0.93 + [0, -0.08, 0]
        p.card("moss", q - side / 2, q + side / 2, way(a) * 0.16 + [0, tall * p.rand(0.8, 1.15), 0], as_blades(i + seed), tone=0.5)
    for i in range(max(count // 2, 2)):
        a = 2.4 * i + p.rand(0, 1)
        t = 0.62 * ((i + 0.3) / (count // 2)) ** 0.5
        q = at + way(a) * [wide * t, 1, long * t] + [0, high * (1 - t ** 3) - 0.1, 0]
        side = way(a + p.rand(0.6, 2.4)) * p.rand(0.5, 0.75)
        p.card("moss", q - side / 2, q + side / 2, way(a) * 0.12 + [0, tall * p.rand(0.85, 1.2), 0], as_blades(i + 7 + seed, 0.45), tone=0.62)


@growth(rate=COARSE, seed=21, deep=0.6)
def moss_bed(p):
    # a bank: pillows of different heights pressed together
    for k, (x, z, w, l, h) in enumerate(((0, 0, 0.95, 0.85, 0.62), (0.85, 0.35, 0.7, 0.75, 0.42), (-0.8, 0.4, 0.72, 0.65, 0.46),
                                         (0.35, -0.8, 0.75, 0.6, 0.38), (-0.55, -0.62, 0.6, 0.62, 0.32), (0.1, 0.95, 0.7, 0.55, 0.34))):
        mound(p, [x, 0, z], w, l, h, 7, p.rand(0.44, 0.58))
        fringe(p, [x, 0, z], w, l, h, 5, seed=k)


@growth(rate=COARSE, seed=22, deep=0.6)
def moss_bed_b(p):
    for k, (x, z, w, l, h) in enumerate(((0.1, 0.1, 0.8, 0.95, 0.86), (-0.72, -0.2, 0.66, 0.7, 0.5), (0.72, -0.4, 0.6, 0.62, 0.44),
                                         (-0.2, -0.85, 0.7, 0.5, 0.34), (0.3, 0.95, 0.55, 0.5, 0.3))):
        mound(p, [x, 0, z], w, l, h, 7, p.rand(0.42, 0.55))
        fringe(p, [x, 0, z], w, l, h, 5, seed=k + 3)


@growth(rate=COARSE, seed=25, deep=0.6)
def moss_pad(p):
    # low and thin, for the edge of the carpet
    for k, (x, z, w, l, h) in enumerate(((0, 0, 0.62, 0.55, 0.24), (0.5, 0.25, 0.42, 0.4, 0.17), (-0.42, 0.3, 0.4, 0.36, 0.15),
                                         (0.05, -0.5, 0.4, 0.32, 0.14))):
        mound(p, [x, 0, z], w, l, h, 6, p.rand(0.48, 0.62))
        fringe(p, [x, 0, z], w, l, h, 3, 0.3, seed=k)


@growth(seed=23)
def moss_tuft(p):
    # brighter than the beds and standing up like a crown, so that you see what to take
    mound(p, [0, 0, 0], 0.34, 0.32, 0.2, 5, 0.55)
    for i in range(9):
        a = 2.4 * i
        t = (i / 9) ** 0.5
        q = way(a) * 0.2 * t + [0, 0.04, 0]
        side = way(a + math.pi / 2) * 0.44
        up = way(a, 1.4 - 0.75 * t) * p.rand(0.42, 0.56)
        p.card("leaf" if i % 3 else "moss", q - side / 2, q + side / 2, up, as_blades(i, 0.4), tone=0.44 + 0.25 * (1 - t))


@growth(seed=24)
def moss_stalk(p):
    p.sway = lambda q: 0.035 * max(q[1], 0) ** 1.6
    for x, z, high, a, r in ((0, 0, 2.75, 0.5, 0.034), (0.16, 0.1, 2.2, 1.9, 0.028), (-0.14, 0.08, 1.75, 4.4, 0.026)):
        d = way(a)
        at = vec([x, -0.05, z])
        pts = [at, at + [0, high * 0.4, 0] + d * 0.05, at + [0, high * 0.75, 0] + d * 0.2, at + [0, high * 0.93, 0] + d * 0.38,
               at + [0, high * 0.94, 0] + d * 0.52]
        p.tube("coral" if x == 0 else "sap", pts, [r * 1.2, r, r * 0.8, r * 0.7, r * 0.7], 5, tone=0.36, caps=(False, False))
        # the spore case hangs from the bend
        e = pts[-1]
        dd = unit(d * 0.75 + [0, -0.65, 0])
        p.tube("sap", [e - dd * 0.02, e + dd * 0.08, e + dd * 0.24, e + dd * 0.32], [r, r * 2.6, r * 2.8, r * 1.9], 6, tone=0.6)
        p.tube("leaf", [e + dd * 0.31, e + dd * 0.35, e + dd * 0.43], [r * 2.1, r * 1.6, 0], 6, tip=True, tone=0.8)
        for k in range(3):
            y = high * (0.05 + 0.09 * k)
            b = a + 2.2 * k
            side = way(b + math.pi / 2) * 0.24
            p.card("moss", at + [0, y, 0] - side / 2, at + [0, y, 0] + side / 2, way(b, 0.8) * 0.4, as_frond, tone=0.6)


@growth(seed=26)
def mushrooms(p):
    for x, z, h, r, lx, lz in ((0, 0, 0.62, 0.27, 0.1, 0.05), (0.3, 0.1, 0.4, 0.2, 0.3, 0.1), (-0.25, 0.14, 0.34, 0.18, -0.3, 0.2),
                              (0.06, 0.32, 0.22, 0.14, 0.05, 0.4), (-0.12, -0.26, 0.26, 0.15, -0.1, -0.3)):
        shroom(p, [x, 0, z], h, r, "coral", (lx, lz), dots=3 if r > 0.17 else 1, tone=0.55, sides=6, plain=True)


@growth(seed=27)
def glowcap(p):
    for x, z, h, r, lx, lz in ((0, 0, 0.5, 0.21, 0.12, 0.0), (0.24, 0.12, 0.34, 0.15, 0.3, 0.2), (-0.2, 0.16, 0.42, 0.16, -0.25, 0.1),
                              (0.02, -0.22, 0.24, 0.11, 0.0, -0.4)):
        shroom(p, [x, 0, z], h, r, "teal", (lx, lz), dots=3 if r > 0.14 else 2, tone=0.62, glow="CFFFE6", gills="6FE8CC", sides=7)


@growth(seed=28)
def fern(p):
    p.sway = lambda q: 0.03 * max(q[1], 0)
    # fronds one over another, and one that is still rolled up
    for a, long, up in ((0.3, 0.85, 1.0), (1.35, 0.72, 0.8), (2.4, 0.85, 1.0), (3.5, 0.75, 0.8), (4.5, 0.85, 1.0), (5.5, 0.72, 0.8),
                        (0.9, 0.62, 1.5), (3.0, 0.62, 1.45), (5.0, 0.6, 1.5)):
        pts = [way(a) * long * t * (0.95 if up < 1.2 else 0.6) + [0, 0.62 * up * long * math.sin(2.1 * t), 0] for t in (0, 0.35, 0.7, 1.0)]
        side = way(a + math.pi / 2) * 0.5 * (long / 0.8)
        p.strip("leaf", pts, [side] * 4, as_frond, tone=p.rand(0.46, 0.64))
    roll = [vec([0, 0, 0]), vec([0.02, 0.35, 0.02])]
    for i in range(9):
        t = 0.5 - 0.72 * i
        r = 0.115 * (1 - i / 10)
        roll.append(vec([0.02, 0.5, 0.02]) + [r * math.cos(t) - 0.09, r * math.sin(t) + 0.05, 0.0][0:3])
    p.tube("leaf", roll, [0.028, 0.024] + [0.024 - 0.0018 * i for i in range(9)], 5, tone=0.68)


@growth(rate=COARSE, seed=29, deep=0.6)
def lichen(p):
    fans(p, 6, 0.56)


@growth(rate=COARSE, seed=31, deep=0.6)
def lichen_b(p):
    fans(p, 5, 0.46)


def fans(p, outer, wide):
    """A rosette of low fans, one over another, paler toward their rims."""
    for ring, (count, out, up, tone) in enumerate(((outer, 0.5, 0.02, 0.44), (4, 0.24, 0.12, 0.56), (3, 0.04, 0.24, 0.68))):
        for i in range(count):
            a = math.tau * (i + 0.5 * ring + p.rand(-0.12, 0.12)) / count
            at = way(a) * wide * out * p.rand(0.85, 1.1) + [0, 0.07 + 0.07 * ring, 0]
            r = wide * (0.95 - 0.12 * ring) * p.rand(0.9, 1.12)
            d = way(a, up + p.rand(-0.04, 0.06)) * r
            side = way(a + math.pi / 2) * 2 * r + [0, p.rand(-0.08, 0.08), 0]
            p.card("lichen", at - side / 2, at + side / 2, d, as_fan(i + 3 * ring, 2 + i % 2), tone=tone)


@growth(seed=32)
def cup_lichen(p):
    for i in range(5):
        a, t = 2.4 * i, 0.09 * i
        at = way(a) * t * 0.7
        h, r = p.rand(0.16, 0.36), p.rand(0.05, 0.075)
        d = way(a, 1.25)
        p.tube("lichen", [at - [0, 0.03, 0], at + d * h * 0.7, at + d * h], [r * 0.4, r * 0.45, r * 1.25], 6, tone=0.5, caps=(False, False))
        q = at + d * h
        p.face("red", [q + r * 0.9 * way(-b) for b in (math.tau * k / 6 for k in range(6))][::-1], tone=0.6)


# what others left ------------------------------------------------------------------------


@growth(seed=34)
def shell(p):
    # half of a beetle's back, open side down, an orange band along its rim
    n, m = 7, 5
    size = vec([0.5, 0.46, 0.82])

    def at(i, j, k=1.0):
        t = math.pi * (0.1 + 0.86 * i / m)
        a = math.pi * (j / n - 0.5) * 1.06
        r = math.sin(t) ** 0.7
        return vec([math.sin(a) * r * size[0] * k, math.cos(a) * r * size[1] * k - 0.06, -math.cos(t) * size[2] * k])

    for i in range(m):
        for j in range(n):
            rim = j in (0, n - 1)
            f = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]
            p.face("sap" if rim else "chitin", f, grain=(0, 0, 1), tone=0.4 if rim else 0.4)
            p.face("wood", [at(i, j + 1, 0.94), at(i + 1, j + 1, 0.94), at(i + 1, j, 0.94), at(i, j, 0.94)], grain=(0, 0, 1), tone=0.2)
    for i in range(m):  # the seam down the back
        a, b = at(i, n / 2, 1.02), at(i + 1, n / 2, 1.02)
        p.limb("chitin", a, b, 0.022, 0.022, 4, tone=0.7, caps=(False, False))
    p.tube("limb", [[0.45, 0.02, 0.3], [0.66, 0.22, 0.42], [0.85, 0.0, 0.5]], [0.04, 0.035, 0.015], 5, tone=0.6)


@growth(seed=35)
def silk_bundle(p):
    a, b = vec([-0.05, 0.1, 0.0]), vec([0.06, 0.98, 0.04])
    pts = [a + (b - a) * t for t in (0, 0.16, 0.45, 0.8, 1.0)]

    def wound(q):  # the threads round it
        t = np.arctan2(q[..., 0], q[..., 2])
        y = (q[..., 1] + 0.05 * np.sin(t)) * 7.5
        return np.where(np.abs(y - np.round(y)) < 0.13, 2.0, 0.0)

    p.tube("silk", pts, [0.07, 0.21, 0.28, 0.17, 0], 7, tip=True, tone=0.5, caps=(True, False), marks=wound)
    for t in (0.5, 1.8, 3.0, 4.3, 5.5):  # stretched to the ground
        q = way(t)
        p.limb("silk", vec([0, p.rand(0.5, 0.9), 0.02]) + q * 0.14, q * p.rand(0.55, 0.85) - [0, 0.03, 0], 0.018, 0.012, 3, tone=0.85, caps=(False, False))


@growth(seed=48, rate=COARSE, deep=0.6)
def moss_far(p):
    # what a bank of moss is from afar
    for x, z, w, l, h in ((0, 0, 0.98, 0.9, 0.68), (0.8, 0.4, 0.75, 0.75, 0.46), (-0.75, -0.2, 0.78, 0.8, 0.5)):
        turn = p.rand(0, 1)
        rings = [[vec([x + w * k * math.sin(turn + a), h * y, z + l * k * math.cos(turn + a)]) for a in (math.tau * i / 6 for i in range(6))]
                 for k, y in ((1.0, -0.12), (0.8, 0.66))]
        p.skin("moss", rings + [[vec([x, h, z])]], caps=(False, False), tone=0.44)


# small things without a use ----------------------------------------------------------------


@growth(seed=41)
def d_splinters(p):
    for i in range(4):
        a = 1.7 * i
        splinter(p, way(a) * 0.12 * i + [0, 0.02, 0], way(a + 2, 0.2), p.rand(0.2, 0.36), 0.026)


@growth(seed=42)
def d_leaf(p):
    # three, one over another, their tips curled up
    for a, x, z, long, mat, tone in ((0.3, -0.1, -0.12, 0.5, "sap", 0.36), (2.3, 0.12, -0.02, 0.44, "wood", 0.62), (4.2, 0.02, 0.12, 0.4, "leaf", 0.36)):
        d = way(a) * long
        side = way(a + math.pi / 2) * 0.27
        q = vec([x, 0.05, z])
        p.strip(mat, [q - d / 2, q + [0, 0.05, 0], q + d / 2 + [0, 0.13, 0]], [side] * 3, as_leaf, tone=tone)


@growth(seed=43)
def d_dirt(p):
    for x, z, r in ((0, 0, 0.13), (0.17, 0.08, 0.08), (-0.12, 0.13, 0.07)):
        p.blob("dirt", [x, r * 0.35, z], [r, r * 0.7, r], 6, 3, 0.15, tone=0.55)


@growth(seed=44)
def d_bark(p):
    for x, z, w, l in ((0, 0, 0.12, 0.2), (0.2, 0.14, 0.07, 0.12), (-0.17, 0.12, 0.08, 0.1)):
        p.chunk("bark", p.outline(w, l, 5, 0.25, (x, -0.01, z)), 0.05, 0.8, (0.2, 0), tone=0.62)


@growth(seed=45)
def d_roots(p):
    p.tube("wood", [[-0.35, 0.0, 0], [-0.1, 0.09, 0.06], [0.12, 0.03, -0.03], [0.38, 0.05, 0.08]], [0.025, 0.022, 0.018, 0.006], 4, tone=0.62)
    p.tube("wood", [[-0.05, 0.07, 0.05], [0.08, 0.14, 0.2], [0.2, 0.02, 0.32]], [0.016, 0.013, 0.005], 4, tone=0.55)


@growth(seed=46)
def d_leg(p):
    p.tube("limb", [[-0.24, 0.02, 0], [0.02, 0.15, 0.04]], [0.034, 0.026], 5, tone=0.75)
    p.tube("limb", [[0.02, 0.15, 0.04], [0.28, 0.0, 0.1]], [0.028, 0.006], 5, tone=0.62)
    p.blob("sap", [0.02, 0.15, 0.04], [0.036, 0.032, 0.036], 5, 2, tone=0.4)


@growth(seed=47)
def d_mushrooms(p):
    for x, z, h, r in ((0, 0, 0.16, 0.06), (0.1, 0.06, 0.1, 0.045), (-0.08, 0.07, 0.12, 0.04)):
        p.limb("mush", [x, -0.02, z], [x + 0.01, h, z], 0.016, 0.012, 4, tone=0.7, caps=(False, False))
        cap(p, "sap", [x + 0.01, h, z], r, r * 0.8, (0.2, 0), 6, tone=0.6)


def made_by(i):
    return MADE[i][1]()


if __name__ == "__main__":
    from multiprocessing import Pool

    with Pool() as pool:
        meshes = pool.map(made_by, range(len(MADE)))
    made = [(name, glb.write(f"models/growths/{name}.glb", mesh)) for (name, _), mesh in zip(MADE, meshes)]
    if len(sys.argv) > 1:
        glb.sheet(sys.argv[1], made, 7, 260)
