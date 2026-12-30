"""The ten spell grafts, Pursuit, and the two spells that fly (Sap Dart, Spindle).

Run from tools/slice with Python, numpy and Pillow:

    python3 spell_models.py [contact sheet.png]

It also draws their portraits in godot/ui/art/items, as interface.py does for every item.

They are painted by `paint.Painter` like every other item, so a texel is the same size
on every face and on every spell: RATE texels per metre of the finished model, whether it
lies in the pouch (0.36 m) or flies (0.55 m). Details smaller than a few texels are not
modelled: they are cards, flat faces cut out in whole texels (root hairs, teeth, combs,
wing membranes, wound thread, strands).

Shapes are drawn in units of about a fifth of the finished size, flat in x and y with a
little depth in z, y up; a flying spell looks down -Z (its +x).
"""
import math
import os
import sys

import numpy as np

import glb
import interface
import paint
from paint import Painter, unit, vec

RATE = 90  # texels per metre, as items.py
DEEP = 0.03  # metres of shadow the paint takes into account

# Colours of the spells, from dark to light, beside the house rows.
for name, row in {
    "ember": "600E12 B72C13 F86616 FFA322 FFD45C FFF68A",
    "gold": "592416 A74D1D E78823 FFC350 FFE27A FFF0A2",
    "bone": "44252C 986047 E2AA65 FFE3A0 FFF6D5",
    "jade": "053338 087157 2ABF81 67E8AC CDFFE5",
    "aqua": "072942 12637A 19A1AB 63E7DF D3FFFF",
    "blue": "10162A 203550 345C83 64A3CB C7F6FF",
    "sky": "11314B 1F7199 45AFDE 97EAFF EFFFFF",
}.items():
    paint.ROWS[name] = np.array([[int(c[i:i + 2], 16) for i in (0, 2, 4)] for c in row.split()], float)
paint.FEEL.update({"bone": (1.2, 0.5, 0.4, 9)})
paint.DEEP.update({"bone": (0.8, 1.2)})

MADE = []  # (folder, name, size, draw, flies)


def spell(name, size=0.36, folder="items", flies=False):
    def add(f):
        MADE.append((folder, name, size, f, flies))
        return f
    return add


# shapes ----------------------------------------------------------------------------------


def rod(p, mat, points, radii, sides=5, flat=1.0, **how):
    """A tube whose ends may come to a point (radius 0)."""
    points, radii = [vec(q) for q in points], list(radii)
    if radii[0] == 0 and radii[-1] == 0:
        k = int(np.argmax(radii))
        rod(p, mat, points[:k + 1][::-1], radii[:k + 1][::-1], sides, flat, **how)
        rod(p, mat, points[k:], radii[k:], sides, flat, **how)
        return
    if radii[0] == 0:
        points, radii = points[::-1], radii[::-1]
    tip = radii[-1] == 0
    p.tube(mat, points, radii, sides, flat=flat, tip=tip, **how)


def gem(p, at, r, mat, sides=6, **how):
    x, y, z = at
    rod(p, mat, [(x, y - r, z), (x, y - 0.1 * r, z), (x, y + 0.45 * r, z), (x, y + r, z)], [0, r, 0.82 * r, 0], sides,
        grain=(0, 1, 0), **how)


def band(p, mat, y, r, w, sides=8, **how):
    """A closed ring around the y axis."""
    pts = [(r * math.cos(a), y, r * math.sin(a)) for a in np.linspace(0, math.tau, sides + 1)]
    p.tube(mat, pts, [w] * (sides + 1), 3, caps=(False, False), **how)


def curve(points, n=24):
    """A smooth line through a few points (Catmull-Rom)."""
    q = [vec(x) for x in points]
    q = [2 * q[0] - q[1], *q, 2 * q[-1] - q[-2]]
    out = []
    for i in range(1, len(q) - 2):
        a, b, c, d = q[i - 1:i + 3]
        for t in np.linspace(0, 1, max(2, n // (len(q) - 3)), endpoint=False):
            out.append(0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t * t + (3 * b - a - 3 * c + d) * t ** 3))
    out.append(q[-2])
    return out


def ribbon(p, mat, points, wide, normal=(0, 0, 1), shape=None, **how):
    """Cards along a line, `wide` across it in the plane whose normal is `normal`."""
    points = [vec(x) for x in points]
    sides = []
    for i in range(len(points)):
        d = unit(points[min(i + 1, len(points) - 1)] - points[max(i - 1, 0)])
        w = wide[i] if hasattr(wide, "__len__") else wide
        sides.append(unit(np.cross(vec(normal), d)) * w)
    p.strip(mat, points, sides, shape or solid, **how)


def solid(x, y, wide, high):
    return (x >= 0) & (x <= 1)


def strand(x, y, wide, high):
    """One texel down the middle."""
    return np.abs(x - 0.5) * wide < 0.6


# shapes on cards, in texels ----------------------------------------------------------------


def lashing(x, y, wide, high):
    """Thread tied across in an X, and wound above and below it."""
    d = np.minimum(np.abs(x - y), np.abs(x + y - 1)) * wide
    row = np.floor(np.clip(y, 0, 0.9999) * high)
    return (x >= 0) & (x <= 1) & (y >= 0) & (y <= 1) & ((d < 0.8) | (((y < 0.2) | (y > 0.8)) & (row % 2 < 1)))


def teeth(n):
    def shape(x, y, wide, high):
        f = np.modf(np.clip(x, 0, 0.9999) * n)[0]
        return (y >= 0) & (y <= 1 - np.abs(2 * f - 1) ** 0.8)
    return shape


def hairs(seed, every=2.0):
    """Root hairs: one texel wide, of uneven length, with a gap between."""
    def shape(x, y, wide, high):
        i = np.floor(np.clip(x, 0, 0.9999) * wide)
        k = np.modf(np.abs(np.sin(i * 12.9898 + seed * 78.233) * 43758.5453))[0]
        return (i % every < 1) & (y >= 0) & (y < 0.35 + 0.65 * k)
    return shape


def comb(teeth_n):
    """A spine with tines across the far side."""
    def shape(x, y, wide, high):
        f = np.modf(np.clip(y, 0, 0.9999) * teeth_n)[0]
        spine = np.abs(x - 0.15) * wide < 0.8
        reach = 0.95 - 0.55 * y
        return (y >= 0) & (y <= 1) & (spine | ((f < 0.5) & (x >= 0.15) & (x <= reach)))
    return shape


def wing(x, y, wide, high):
    """A mayfly wing from its root (y=0): a long lens, fullest beyond the middle."""
    half = 0.5 * np.sin(np.pi * np.clip(y, 0, 1) ** 0.7) ** 0.7
    return (y >= 0) & (y <= 1) & (np.abs(x - 0.5) <= half)


def wing_veins(a, side, up, rate):
    def marks(q):
        r = q - a
        x = (r @ unit(side)) * rate
        y = (r @ unit(up)) * rate
        vein = (np.abs(x - 0.18 * y) % 5 < 1) | (np.abs(np.modf(y / 6 + 0.03 * x)[0]) < 0.12)
        return np.where(vein, -1.4, 0.0)
    return marks


def leaflet(x, y, wide, high):
    half = 0.5 * np.sin(np.pi * np.clip(y, 0, 1)) ** 0.8
    return (y >= 0) & (y <= 1) & (np.abs(x - 0.5) <= half)


def wound(n, cross=True):
    """Thread wound round and round: rows a texel high, and a strand that crosses them."""
    def shape(x, y, wide, high):
        row = np.floor(np.clip(y, 0, 0.9999) * high)
        line = (row % max(1, round(high / n)) < 1)
        over = np.abs(np.modf(x + y * 0.5)[0] * wide - 0.5) < 0.7 if cross else False
        return (x >= 0) & (x <= 1) & (y >= 0) & (y <= 1) & (line | over)
    return shape


# the spells ------------------------------------------------------------------------------


def sap_dart_body(p):
    # a drop of amber sap drawn out to a bright point, with three films of resin at its tail
    rod(p, "red", [(-1, 0, 0), (-0.67, 0, 0)], [0, 0.42], 6, tone=0.5)
    rod(p, "ember", [(-0.67, 0, 0), (-0.31, 0, 0), (0.75, 0, 0)], [0.42, 0.36, 0.115], 6, tone=0.55, grain=(1, 0, 0))
    rod(p, "gold", [(0.75, 0, 0), (1.35, 0, 0)], [0.115, 0], 6, glow="FFF68A")
    ribbon(p, "bone", [(-0.6, 0.33, 0.12), (-0.1, 0.29, 0.12), (0.6, 0.12, 0.06)], [0.06, 0.05, 0.02], normal=(0, 1, 0.3),
           tone=0.8)
    for k in range(3):
        a = k * math.tau / 3 + 0.4
        d = vec([0, math.cos(a), math.sin(a)])
        p.card("gold", vec([-0.5, 0, 0]) + d * 0.3, vec([-0.85, 0, 0]) + d * 0.2, d * 0.2, wing, tone=0.6)


@spell("graft_bolt")
def graft_bolt(p):
    sap_dart_body(p)


@spell("sap_dart", 0.55, "spells", flies=True)
def sap_dart(p):
    sap_dart_body(p)


def spindle_body(p):
    # the cocoon: a spindle wound with thread that pays out one strand
    rod(p, "aqua", [(-1, 0, 0), (-0.38, 0, 0), (0.17, 0, 0), (1, 0, 0)], [0, 0.5, 0.48, 0], 6, tone=0.5, grain=(1, 0, 0))
    for x0, x1 in ((-0.62, -0.38), (-0.18, 0.1), (0.3, 0.52)):
        r0 = 0.5 * (1 - abs(min(x0, 0.17) + 0.1) * 0.2) + 0.03
        ring = [(x0, r0 * math.cos(a), r0 * math.sin(a)) for a in np.linspace(0, math.tau, 9)]
        for a, b in zip(ring, ring[1:]):
            a, b = vec(a), vec(b)
            p.card("silk", a, b, vec([x1 - x0, 0, 0]), wound(3), tone=0.75)
    pts = curve([(0.98, 0, 0), (1.25, 0.12, 0.05), (1.5, 0.5, 0.1), (1.6, 0.95, 0.1)], 8)
    ribbon(p, "silk", pts, 0.035, normal=(0, 0, 1), shape=strand, tone=0.85)
    p.blob("silk", [1.6, 0.98, 0.1], [0.07, 0.07, 0.07], 5, 3, tone=0.8)


@spell("graft_silk")
def graft_silk(p):
    spindle_body(p)


@spell("spindle", 0.55, "spells", flies=True)
def spindle(p):
    spindle_body(p)


def root_curl(p, a, turn, mat="leaf", tip="gold", hair_seed=0):
    """One root of Bind: out from the middle, curling back on itself, a leaf at its tip and
    hairs along its outer side."""
    pts = [(r * math.cos(a + u), r * math.sin(a + u), z) for r, u, z in
           [(0.03, 0, -0.17), (0.51, 0, 0), (0.88, 0.47 * turn, 0.03), (0.9, 0.96 * turn, 0.07), (0.62, 1.3 * turn, 0.15)]]
    rod(p, "bark", pts[:2], [0.15, 0.23], 5, tone=0.5)
    rod(p, mat, pts[1:], [0.23, 0.17, 0.11, 0.06], 5, tone=0.5)
    e, d = vec(pts[-1]), vec(pts[-1]) - vec(pts[-2])
    ribbon(p, tip, [e, e + unit(d) * 0.28 + vec([0, 0, 0.04])], [0.16, 0.16], shape=leaflet, tone=0.6)
    for i in range(1, 4):
        q0, q1 = vec(pts[i]), vec(pts[i + 1])
        out = unit(np.cross(q1 - q0, [0, 0, 1])) * turn * -1
        p.card("bone", q0 + out * 0.12, q1 + out * 0.1, out * 0.2, hairs(hair_seed + i, 1.5), tone=0.75)


@spell("graft_bind")
def graft_bind(p):
    # three roots that curl from a golden seed
    for k in range(3):
        root_curl(p, k * math.tau / 3 + 0.32, 1, hair_seed=k * 5)
    gem(p, (0, 0, 0.15), 0.28, "gold", 5, tone=0.75)


@spell("graft_sever")
def graft_sever(p):
    # a crescent of bone and ember sweeping from right to left, its inner edge serrated
    pts = [(-0.1, 0.9, 0), (-0.71, 0.58, 0), (-0.9, 0, 0), (-0.52, -0.43, 0), (0.94, -0.76, 0)]
    rod(p, "bone", pts[:2], [0, 0.22], 5, flat=0.5, tone=0.7)
    rod(p, "gold", pts[1:3], [0.22, 0.26], 5, flat=0.5, tone=0.55, caps=(False, False))
    rod(p, "ember", pts[2:4], [0.26, 0.2], 5, flat=0.5, tone=0.5, caps=(False, False))
    rod(p, "red", pts[3:], [0.2, 0], 5, flat=0.5, tone=0.5)
    inner = curve([(-0.62, 0.48, 0), (-0.72, 0, 0), (-0.38, -0.3, 0), (0.6, -0.56, 0)], 8)
    for a, b in zip(inner, inner[1:]):
        out = unit(np.cross(b - a, [0, 0, 1]))
        p.card("bone", a, b, out * 0.22, teeth(2), tone=0.85)


@spell("graft_impulse")
def graft_impulse(p):
    for j in range(3):
        band(p, "red" if j < 2 else "gold", -0.54 + j * 0.48, 0.86 - 0.20 * j, 0.115, 7, tone=0.55)
    gem(p, (0, 0.1, 0), 0.41, "ember", 5, tone=0.6)


@spell("graft_perception")
def graft_perception(p):
    # the filter feeder's calm eye in a ring of combs
    gem(p, (0, 0, 0), 0.48, "jade", 6, tone=0.5)
    for k in range(8):
        a = k * math.tau / 8
        d, side = vec([math.cos(a), math.sin(a), 0]), vec([-math.sin(a), math.cos(a), 0])
        foot = d * 0.38
        p.card("aqua", foot - side * 0.2, foot + side * 0.2, d * 0.72, comb(4), tone=0.65, top=side * 0.24)
    gem(p, (0, 0, 0.4), 0.22, "blue", 4, glow="C7F6FF")


@spell("graft_sail")
def graft_sail(p):
    # two tall mayfly wings, veined, on a green stalk
    rod(p, "jade", [(0, -1, 0), (0, 0, 0), (0, 0.48, 0)], [0, 0.13, 0], 5, tone=0.55)
    for s in (-1, 1):
        root, tip = vec([0.05 * s, -0.6, 0]), vec([1.05 * s, 1.06, 0])
        up = tip - root
        side = unit(np.cross(up, [0, 0, 1])) * 0.62
        a = root - side / 2
        p.card("sky", a, root + side / 2, up, wing, tone=0.6, marks=wing_veins(a, side, up, p.rate))


@spell("graft_float")
def graft_float(p):
    for i in (-1, 1):
        rod(p, "blue", [(0.07 * i, -0.93, 0), (0.69 * i, -0.41, 0), (0.82 * i, 0.2, 0)], [0.12, 0.25, 0.24], 5, tone=0.5)
        rod(p, "jade", [(0.82 * i, 0.2, 0), (0.52 * i, 0.77, 0), (0.22 * i, 1.0, 0)], [0.24, 0.14, 0], 5, tone=0.55)
    gem(p, (0, 0.11, 0), 0.37, "ember", 6, tone=0.7)
    gem(p, (0, -0.88, 0), 0.21, "jade", 4, tone=0.6)


@spell("graft_light")
def graft_light(p):
    gem(p, (0, -0.13, 0), 0.55, "gold", 6, tone=0.8)
    for i in range(4):
        a = math.tau * i / 4
        rod(p, "ember", [(0, 0.42, 0), (0.49 * math.cos(a), 0.23, 0.49 * math.sin(a)), (0.74 * math.cos(a), -0.41, 0.74 * math.sin(a))],
            [0.11, 0.245, 0], 4, tone=0.55)
    rod(p, "leaf", [(0, 0.38, 0), (0.06, 0.62, 0)], [0.09, 0.07], 4, tone=0.5)
    ribbon(p, "leaf", curve([(0.06, 0.6, 0), (0.3, 0.88, 0.05), (0.66, 0.94, 0.1)], 4), 0.26, normal=(0, 0.3, 1), shape=leaflet, tone=0.6)


@spell("graft_construct")
def graft_construct(p):
    for i in range(3):
        x = (i - 1) * 0.5
        rod(p, "bark", [(x, -0.78, 0), (x, 0.41 + 0.2 * i, 0)], [0.36, 0.36], 4, tone=0.5, grain=(0, 1, 0))
        rod(p, "bone", [(x, 0.41 + 0.2 * i, 0), (x, 0.55 + 0.2 * i, 0)], [0.36, 0.29], 4, tone=0.7)
    for y in (-0.43, 0.13):
        rod(p, "gold", [(-0.89, y, 0.24), (0.89, y, 0.24)], [0.36, 0.36], 4, flat=0.34, tone=0.55, grain=(1, 0, 0))
        for i in range(3):
            x = (i - 1) * 0.5
            p.card("thread", vec([x - 0.2, y - 0.2, 0.37]), vec([x + 0.2, y - 0.2, 0.37]), vec([0, 0.4, 0]), lashing, tone=0.7)


@spell("graft_pursuit")
def graft_pursuit(p):
    for i in (-1, 1):
        rod(p, "aqua", [(-0.88, i * 0.84, 0), (-0.11, 0.48 * i, 0)], [0, 0.23], 5, tone=0.55)
        rod(p, "gold", [(-0.11, 0.48 * i, 0), (0.88, 0, 0)], [0.23, 0.07], 5, tone=0.55)
    gem(p, (-0.43, 0, 0), 0.28, "jade", 6, tone=0.6)


# making ----------------------------------------------------------------------------------


def build(draw, size, flies=False, seed=7):
    """The finished mesh at `size` metres, painted at RATE texels per metre of it."""
    probe = Painter(1.0, seed)
    draw(probe)
    pts = np.concatenate([c["points"] for c in probe.charts])
    k = size / np.ptp(pts, axis=0).max()  # metres per unit
    p = Painter(RATE * k, seed, DEEP / k)
    draw(p)
    m = p.mesh()
    q = m.pos.reshape(-1, 3)
    lo, hi = q.min(0), q.max(0)
    if flies:
        m.pos = (m.pos - (lo + hi) / 2) * k
        m.pos = np.stack([m.pos[..., 2], m.pos[..., 1], -m.pos[..., 0]], -1)
        m.glows[:] = True  # spells in flight give their own light, texture and all
    else:
        m.pos = (m.pos - [(lo[0] + hi[0]) / 2, lo[1], (lo[2] + hi[2]) / 2]) * k
    return m


def texel_sizes(m):
    """Metres per texel of every triangle, to check that none is stretched."""
    out = []
    for t, uv in zip(m.pos, m.uv):
        e3 = np.linalg.norm(t[1] - t[0]), np.linalg.norm(t[2] - t[0])
        e2 = np.linalg.norm(uv[1] - uv[0]), np.linalg.norm(uv[2] - uv[0])
        out += [a / b for a, b in zip(e3, e2) if b > 2]
    return np.array(out)


if __name__ == "__main__":
    os.chdir(os.path.dirname(os.path.abspath(__file__)))
    args = sys.argv[1:]
    made = []
    for folder, name, size, draw, flies in MADE:
        m = glb.write(f"models/{folder}/{name}.glb", build(draw, size, flies))
        s = texel_sizes(m)
        assert abs(np.median(s) * RATE - 1) < 0.05 and s.max() * RATE < 1.3, (name, s.min() * RATE, s.max() * RATE)
        made.append((name, m))
        if folder == "items":  # the portrait in the pouch, as interface.py draws every item's
            interface.save(interface.icon(os.path.join(glb.GODOT, f"models/items/{name}.glb"), 72, yaw=0.45, pitch=0.25),
                           "items/" + name)
    if args:
        glb.sheet(args[0], made, 5, 300, yaw=0.45, pitch=0.25)
