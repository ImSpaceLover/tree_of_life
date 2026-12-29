"""What you carry and build that the studies have no model for: raw materials, organs,
charms, grafts, the two stations and the platform that Bind grows. Run it to write
godot/models/items/*.glb and godot/models/stations/*.glb:

    python3 tools/slice/items.py [contact sheet.png]

Items are about 0.35 m, standing on y = 0. Grafts follow the supplied ones: a body, one
telling detail and a small bright spot.
"""
import math
import sys

import numpy as np

import glb
from growths import broken, cap, mound, plate, shroom, splinter, way
from paint import Painter, unit, vec

MADE = []


def item(folder="items", rate=90, seed=1, size=0.36):
    def add(f):
        def make():
            p = Painter(rate, seed)
            f(p)
            m = p.mesh()
            if size:
                q = m.pos.reshape(-1, 3)
                lo, hi = q.min(0), q.max(0)
                k = size / (hi - lo).max()
                m.pos = (m.pos - [(lo[0] + hi[0]) / 2, lo[1], (lo[2] + hi[2]) / 2]) * k
            return m
        MADE.append((folder, f.__name__, make))
        return make
    return add


# the first wand --------------------------------------------------------------------------


@item(rate=68, seed=50, size=0.78)
def twig_wand(p):
    # a crooked twig with a drop of sap set in its fork, bound with fibre
    pts = [[0, 0, 0], [0.015, 0.2, 0.01], [-0.02, 0.42, 0], [0.02, 0.62, 0.0]]
    p.tube("wood", pts, [0.03, 0.036, 0.03, 0.026], 6, tone=0.45)
    p.tube("wood", [[-0.015, 0.4, 0], [-0.09, 0.48, 0.02], [-0.1, 0.56, 0.02]], [0.017, 0.013, 0.005], 5, tone=0.4)
    for s in (-1, 1):
        p.tube("wood", [[0.02, 0.6, 0], [0.02 + 0.055 * s, 0.68, 0], [0.02 + 0.03 * s, 0.77, 0]], [0.018, 0.014, 0.004], 5, tone=0.5)
    p.blob("sap", [0.02, 0.685, 0], [0.032, 0.045, 0.032], 6, 3, glow="FFC674")
    for y in (0.13, 0.17, 0.21):
        p.limb("pale", [0.01, y, 0.006], [0.012, y + 0.026, 0.008], 0.043, 0.043, 6, tone=0.6)
    p.leaf("leaf", [-0.1, 0.55, 0.02], [-0.17, 0.62, 0.05], 0.032, tone=0.55, parts=2)


@item(rate=68, seed=61, size=0.74)
def splinter_wand(p):
    # a shard of heartwood, jagged where it broke, bark still on its foot, a live shoot wound around it
    pts = [vec([0, 0, 0]), vec([0.012, 0.2, 0]), vec([-0.012, 0.44, 0.006]), vec([0.03, 0.8, 0])]
    p.tube("pale", pts, [0.032, 0.046, 0.04, 0], 4, tip=True, tone=0.66)
    p.tube("pale", [[0.03, 0.3, 0.01], [0.075, 0.47, 0.012], [0.12, 0.6, 0.01]], [0.024, 0.02, 0], 3, tip=True, tone=0.5)
    p.tube("pale", [[-0.03, 0.22, -0.01], [-0.075, 0.36, 0], [-0.1, 0.47, 0]], [0.022, 0.017, 0], 3, tip=True, tone=0.8)
    p.tube("wood", [[-0.002, -0.01, 0], [0.004, 0.07, 0], [0.012, 0.17, 0]], [0.04, 0.05, 0.05], 5, tone=0.4)
    turns = [[0.068 * math.cos(a), 0.12 + 0.047 * a, 0.068 * math.sin(a)] for a in np.linspace(0.3, 8.2, 13)]
    p.tube("leaf", turns, list(np.linspace(0.024, 0.013, 13)), 4, tip=True, tone=0.66)
    end = vec(turns[-1])
    for at, to, wide in ((end, [-0.15, 0.13, 0.02], 0.05), (end, [0.02, 0.17, 0.05], 0.042), (vec(turns[5]), [-0.13, 0.05, 0.03], 0.042)):
        p.leaf("leaf", at, at + vec(to), wide, tone=0.75, parts=2)


# raw materials ---------------------------------------------------------------------------


@item(seed=2, rate=70)
def wood(p):
    for x, y, a in ((-0.09, 0.07, 0.12), (0.09, 0.07, -0.08), (0.0, 0.2, 0.05)):
        d = way(a) * 0.3
        broken(p, vec([x, y, 0]) - d, vec([x, y, 0]) + d, 0.075, 6)
    for z in (-0.12, 0.14):
        ring = [[x, y, z] for x, y in ((0.05, 0.285), (0.1, 0.22), (0.18, 0.1), (0.17, 0.02), (0.1, -0.015), (-0.1, -0.015), (-0.17, 0.02), (-0.18, 0.1),
                                       (-0.1, 0.22), (-0.05, 0.285), (0.05, 0.285))]
        p.tube("pale", ring, [0.016] * 11, 4, tone=0.4, caps=(False, False))


@item(seed=3, rate=70)
def bark(p):
    plate(p, [0, 0, 0], 0.4, 0.55, 0.3, 0.1, 0.05, tone=0.5)
    plate(p, [-0.03, 0.09, 0.02], 0.34, 0.45, -0.25, 0.12, 0.05, tone=0.62)


@item(seed=4, rate=80)
def fibre(p):
    for i in range(9):
        a = math.tau * i / 9
        o = way(a) * 0.05
        p.tube("pale", [o * 2.2 - [0, 0, 0], o * 0.9 + [0, 0.22, 0], o * 1.2 + [0, 0.34, 0], way(a) * 0.19 + [0, 0.47 + 0.05 * (i % 3), 0]],
               [0.03, 0.028, 0.026, 0.01], 5, tone=p.rand(0.45, 0.72))
    ring = [way(t) * 0.085 + [0, 0.235, 0] for t in (math.tau * i / 8 for i in range(9))]
    for dy in (-0.02, 0.015):
        p.tube("coral", [q + [0, dy, 0] for q in ring], [0.018] * 9, 4, tone=0.5, caps=(False, False))


@item(seed=5, rate=80)
def resin(p):
    p.tube("amber", [[0, 0, 0], [0, 0.09, 0], [0.01, 0.2, 0], [0.05, 0.33, 0.01], [0.09, 0.4, 0.01]], [0.13, 0.17, 0.14, 0.05, 0.01], 8, tone=0.45)
    p.blob("amber", [0.17, 0.05, 0.08], [0.065, 0.055, 0.06], 6, 3, tone=0.55)
    p.face("amber", [[-0.075, 0.11, 0.146], [-0.03, 0.1, 0.157], [-0.025, 0.19, 0.142], [-0.06, 0.21, 0.125]], glow="FFE6A0")


@item(seed=17, rate=80, size=0.32)
def amber(p):
    # squarer than resin, and something is caught in it
    ring = [[0.17, 0, 0.05], [0.1, 0, -0.14], [-0.1, 0, -0.15], [-0.18, 0, 0.02], [-0.07, 0, 0.15], [0.1, 0, 0.14]]
    low = [vec(q) * [0.72, 1, 0.72] for q in ring]
    mid = [vec(q) + [0, 0.12 + 0.03 * (i % 2), 0] for i, q in enumerate(ring)]
    top = [vec(q) * [0.6, 1, 0.55] + [0.02, 0.3 + 0.02 * (i % 3), 0] for i, q in enumerate(ring)]
    p.skin("amber", [low, mid, top], tone=0.36)
    p.blob("chitin", [0.02, 0.2, 0.125], [0.035, 0.05, 0.03], 6, 3, tone=0.3)
    for s in (-1, 1):
        for dy in (-0.02, 0.03):
            p.limb("chitin", [0.02, 0.2 + dy, 0.145], [0.02 + 0.065 * s, 0.2 + dy * 2.4, 0.135], 0.007, 0.005, 3, tone=0.25, caps=(False, False))
    p.face("amber", [[-0.12, 0.16, 0.13], [-0.09, 0.14, 0.14], [-0.06, 0.25, 0.115], [-0.09, 0.27, 0.1]], glow="FFE6A0")


@item(seed=6, rate=70)
def moss(p):
    mound(p, [0, 0.02, 0], 0.2, 0.18, 0.14, 8, 0.55)
    for i in range(9):
        a = 2.4 * i
        t = (i / 9) ** 0.5
        o = way(a) * 0.12 * t + [0, 0.12, 0]
        p.leaf("leaf" if i % 3 else "moss", o, o + way(a, 1.3 - 0.6 * t) * 0.2, 0.034, up=way(a + math.pi, 0.4), parts=2, tone=0.65 - 0.2 * t)


@item(seed=7, rate=80)
def spores(p):
    # a spore case with its lid off
    p.tube("sap", [[0, 0, 0], [0.0, 0.06, 0], [0, 0.18, 0], [0, 0.3, 0], [0, 0.36, 0]], [0.035, 0.11, 0.14, 0.12, 0.09], 8, tone=0.42, caps=(True, False))
    for i in range(8):
        a = math.tau * i / 8
        p.leaf("sap", way(a) * 0.085 + [0, 0.35, 0], way(a) * 0.17 + [0, 0.45, 0], 0.03, up=way(a, 0.3), parts=2, vein=False, tone=0.8)
    for q, r in (((0, 0.4, 0), 0.05), ((0.05, 0.5, 0.03), 0.03), ((-0.05, 0.55, -0.02), 0.024), ((0.01, 0.62, 0.0), 0.018)):
        p.blob("moss", q, [r, r, r], 6, 3, tone=0.95, glow="C6E07A" if r < 0.04 else None)
    p.leaf("leaf", [0.0, 0.03, 0.08], [0.18, 0.12, 0.2], 0.05)


@item(seed=8)
def leaf(p):
    p.leaf("leaf", [-0.06, 0.02, 0], [0.18, 0.4, 0.02], 0.11, up=(-0.6, 0.35, 0.7), parts=4, tone=0.62)
    p.leaf("leaf", [-0.06, 0.02, 0], [-0.24, 0.3, 0.06], 0.075, up=(0.6, 0.35, 0.7), parts=3, tone=0.42)
    p.limb("coral", [-0.03, -0.1, 0], [-0.06, 0.04, 0], 0.012, 0.014, 5, tone=0.4)


@item(seed=9)
def seed(p):
    p.tube("pale", [[0, 0, 0], [0, 0.05, 0], [0.0, 0.15, 0], [0.02, 0.25, 0], [0.04, 0.33, 0]], [0.03, 0.09, 0.12, 0.08, 0.01], 7, tone=0.4)
    p.tube("wood", [[0, -0.01, 0], [0, 0.04, 0], [0, 0.09, 0]], [0.06, 0.1, 0.122], 7, tone=0.5, caps=(True, False))
    p.leaf("leaf", [0.035, 0.31, 0], [0.17, 0.42, 0.03], 0.045, tone=0.7, parts=2)
    p.leaf("leaf", [0.035, 0.31, 0], [-0.07, 0.43, 0.03], 0.035, tone=0.5, parts=2)


@item(seed=10)
def sap(p):
    # a drop in a cupped leaf
    p.leaf("leaf", [-0.24, 0.1, 0], [0.26, 0.1, 0], 0.15, bow=-0.14, fold=0.5, tone=0.5, parts=4)
    p.tube("sap", [[0, 0.05, 0], [0, 0.1, 0], [0, 0.2, 0], [0.0, 0.33, 0], [0.01, 0.42, 0]], [0.06, 0.12, 0.12, 0.05, 0.006], 8, tone=0.66)
    p.face("sap", [[-0.06, 0.13, 0.112], [-0.02, 0.12, 0.122], [-0.015, 0.21, 0.108], [-0.045, 0.23, 0.095]], glow="FFECAC")


@item(seed=11)
def minerals(p):
    for x, z, h, r, dx, dz in ((0, 0, 0.34, 0.075, 0.08, 0), (0.1, 0.05, 0.22, 0.06, 0.5, 0.2), (-0.1, 0.03, 0.25, 0.06, -0.45, 0.15)):
        d = unit([dx, 1, dz])
        u = unit(np.cross(d, [0, 0, 1]))
        w = np.cross(u, d)

        def at(t, k):
            return [vec([x, 0, z]) + d * h * t + r * k * (u * math.cos(b) + w * math.sin(b)) for b in (-math.tau * i / 5 for i in range(5))]

        p.skin("stone", [at(0, 0.8), at(0.62, 1.0)], caps=(True, False), tone=0.62)
        p.skin("frost", [at(0.62, 1.0), [vec([x, 0, z]) + d * h + u * 0.02]], caps=(False, False), tone=0.72)


@item(seed=12)
def chitin(p):
    n = 6
    for i in range(n):
        a, b = -1.2 + 2.4 * i / n, -1.2 + 2.4 * (i + 1) / n

        def at(a, z, k=1.0):
            w = 0.2 * (1 - 0.55 * abs(z) ** 2.2)
            return [w * math.sin(a) * k, w * math.cos(a) * k, 0.26 * z]

        for z0, z1 in ((-1, -0.4), (-0.4, 0.4), (0.4, 1)):
            rim = i in (0, n - 1)
            p.face("sap" if rim else "chitin", [at(a, z0), at(a, z1), at(b, z1), at(b, z0)], grain=(0, 0, 1), tone=0.45 if rim else 0.58)
            p.face("wood", [at(b, z0, 0.9), at(b, z1, 0.9), at(a, z1, 0.9), at(a, z0, 0.9)], grain=(0, 0, 1), tone=0.2)


@item(seed=13)
def lichen_piece(p):
    from growths import fans
    fans(p, 6, 0.2)
    p.chunk("bark", p.outline(0.16, 0.15, 6, 0.15, (0, -0.02, 0)), 0.09, 0.8, tone=0.5)


@item(seed=14)
def mushroom(p):
    shroom(p, [0, 0, 0], 0.26, 0.17, "coral", (0.12, 0.05), dots=5, tone=0.56, sides=9)


# organs: what a creature leaves --------------------------------------------------------------


@item(seed=20)
def organ_needle(p):
    # the threadling's bolt gland: a sac behind a bone needle
    p.tube("coral", [[-0.2, 0.12, 0], [-0.12, 0.14, 0], [0.0, 0.15, 0], [0.1, 0.13, 0]], [0.04, 0.12, 0.11, 0.05], 8, tone=0.5)
    p.tube("pale", [[0.08, 0.13, 0], [0.2, 0.15, 0], [0.4, 0.24, 0]], [0.042, 0.03, 0.002], 5, tone=0.75)
    for s in (-1, 1):
        p.blob("sap", [-0.06, 0.17, 0.095 * s], [0.045, 0.05, 0.03], 6, 3, glow="FFC674")
    p.tube("silk", [[-0.2, 0.12, 0], [-0.28, 0.06, 0.03], [-0.33, 0.1, 0.0]], [0.015, 0.012, 0.004], 4, tone=0.7)


@item(seed=21)
def organ_silk(p):
    # the weaver's silk gland: two lobes, a thread between them
    for s in (-1, 1):
        p.tube("frost", [[0.05 * s, 0.05, 0], [0.12 * s, 0.13, 0], [0.13 * s, 0.25, 0], [0.07 * s, 0.35, 0]], [0.045, 0.09, 0.085, 0.03], 7, tone=0.55)
        p.tube("silk", [[0.07 * s, 0.35, 0], [0.03 * s, 0.4, 0.0], [0.0, 0.47, 0]], [0.02, 0.016, 0.006], 4, tone=0.8)
    p.tube("coral", [[-0.1, 0.06, 0], [0, 0.02, 0.02], [0.1, 0.06, 0]], [0.03, 0.045, 0.03], 6, tone=0.5)
    ring = [[0.24 * math.cos(t), 0.19 + 0.03 * math.sin(3 * t), 0.1 * math.sin(t)] for t in (math.tau * i / 10 for i in range(11))]
    p.tube("silk", ring, [0.011] * 11, 4, tone=0.95, caps=(False, False))


@item(seed=22)
def organ_pulse(p):
    # the centipede's: a ringed muscle, drawn up like a spring
    pts, r = [], []
    for i in range(15):
        t = i / 14
        a = 4.4 * math.pi * t
        pts.append([0.13 * math.cos(a) * (1 - 0.35 * t), 0.05 + 0.33 * t, 0.13 * math.sin(a) * (1 - 0.35 * t)])
        r.append(0.052 + 0.012 * (i % 2) - 0.02 * t)
    p.tube("red", pts, r, 6, tone=0.55)
    p.blob("sap", [0.085, 0.4, 0.0], [0.05, 0.045, 0.05], 6, 3, glow="FFAE4F")
    p.blob("limb", [0.13, 0.04, 0], [0.07, 0.05, 0.07], 6, 3, tone=0.6)


@item(seed=23)
def organ_sieve(p):
    # the filter feeder's: a comb of fine ribs round an eye
    p.tube("teal", [[0, 0, 0], [0, 0.1, 0]], [0.05, 0.07], 7, tone=0.4)
    for i in range(9):
        a = -1.25 + 2.5 * i / 8
        d = vec([math.sin(a), math.cos(a), 0])
        p.tube("frost", [d * 0.06 + [0, 0.12, 0], d * 0.2 + [0, 0.12, 0.03], d * 0.31 + [0, 0.12, -0.01]], [0.024, 0.02, 0.006], 4, tone=0.55 + 0.1 * (i % 2))
    arc = [vec([math.sin(a), math.cos(a), 0]) * 0.17 + [0, 0.12, 0.045] for a in (-1.2 + 2.4 * i / 8 for i in range(9))]
    p.tube("teal", arc, [0.012] * 9, 4, tone=0.8, caps=(False, False))
    p.blob("frost", [0, 0.12, 0.05], [0.055, 0.055, 0.035], 7, 4, glow="CFFFE6")


@item(seed=24)
def organ_gravity(p):
    # the beetle's: a stone that hangs in a cup of horn
    p.blob("sap", [0, 0.27, 0], [0.1, 0.1, 0.1], 8, 5, tone=0.62)
    p.blob("sap", [-0.035, 0.31, 0.085], [0.028, 0.028, 0.02], 5, 2, glow="FFECAC")
    for i in range(3):
        a = math.tau * i / 3 + 0.5
        d = way(a)
        p.tube("pale", [d * 0.03 + [0, 0.03, 0], d * 0.14 + [0, 0.1, 0], d * 0.18 + [0, 0.24, 0], d * 0.11 + [0, 0.42, 0]], [0.045, 0.04, 0.03, 0.004], 5, tone=0.6)
    p.blob("chitin", [0, 0.04, 0], [0.09, 0.05, 0.09], 7, 3, tone=0.55)


@item(seed=25)
def organ_sail(p):
    # the mayfly's: a bulb that two folded wings grow out of
    p.tube("moss", [[0, 0, 0], [0, 0.05, 0], [0, 0.13, 0], [0, 0.19, 0]], [0.04, 0.09, 0.085, 0.04], 7, tone=0.55)
    p.tube("pale", [[0, 0.085, 0], [0, 0.105, 0]], [0.1, 0.1], 7, tone=0.6)
    for s, lean in ((-1, 0.02), (1, 0.0)):
        root = vec([0.02 * s, 0.17, 0])
        edge = [root + [x * s, y, lean + z] for x, y, z in ((0.01, 0.1, -0.02), (0.07, 0.27, -0.03), (0.17, 0.33, 0.0), (0.22, 0.24, 0.03), (0.16, 0.1, 0.03), (0.06, 0.02, 0.02))]
        for k in range(5):
            p.flat("sap" if k == 1 else "wing", [root, edge[k], edge[k + 1]], both=True, grain=edge[k] - root, tone=0.62 + 0.08 * (k % 2))
        for k in (0, 2, 4):
            p.tube("limb", [root, edge[k]], [0.011, 0.003], 4, tone=0.6)
        p.tube("limb", [root, edge[0], edge[1], edge[2]], [0.014, 0.012, 0.009, 0.003], 4, tone=0.6)
    p.blob("sap", [0, 0.12, 0.085], [0.035, 0.04, 0.025], 6, 3, glow="FFC674")


# charms: imbued, for the pouch ------------------------------------------------------------------


@item(seed=30)
def ember_seed(p):
    p.tube("wood", [[0, 0, 0], [0, 0.08, 0], [0, 0.2, 0], [0, 0.3, 0], [0, 0.38, 0]], [0.04, 0.12, 0.14, 0.09, 0.01], 7, tone=0.42,
           marks=lambda q: np.where(np.abs(np.sin(q[..., 1] * 26 + 3 * np.arctan2(q[..., 0], q[..., 2]))) < 0.16, 2.6, 0))
    for a, y in ((0.3, 0.2), (2.4, 0.16), (4.5, 0.24)):
        o = way(a) * 0.125
        p.blob("red", [o[0], y, o[2]], [0.035, 0.06, 0.03], 5, 2, turn=a, glow="FF9A4A")
    ring = [way(t) * 0.1 + [0, 0.28, 0] for t in (math.tau * i / 8 for i in range(9))]
    p.tube("amber", ring, [0.016] * 9, 4, tone=0.7, caps=(False, False))


@item(seed=31)
def sap_heart(p):
    for s in (-1, 1):
        p.tube("sap", [[0.0, 0.0, 0], [0.06 * s, 0.11, 0], [0.1 * s, 0.24, 0], [0.08 * s, 0.33, 0]], [0.01, 0.1, 0.105, 0.05], 7, tone=0.55)
        p.tube("coral", [[0.07 * s, 0.32, 0], [0.09 * s, 0.4, 0.01], [0.15 * s, 0.44, 0]], [0.034, 0.03, 0.022], 5, tone=0.55, caps=(False, True))
    p.blob("sap", [0.0, 0.2, 0.105], [0.035, 0.05, 0.025], 6, 3, glow="FFECAC")
    p.tube("leaf", [[-0.19, 0.2, 0.02], [-0.08, 0.12, 0.12], [0.08, 0.14, 0.12], [0.2, 0.24, 0.02]], [0.012, 0.014, 0.014, 0.008], 4, tone=0.6)


@item(seed=32)
def quick_knot(p):
    pts = []
    for i in range(25):
        t = math.tau * i / 24
        pts.append([0.1 * (math.sin(t) + 2 * math.sin(2 * t)) * 0.62, 0.2 + 0.1 * (math.cos(t) - 2 * math.cos(2 * t)) * 0.62, -0.07 * math.sin(3 * t)])
    p.tube("pale", pts, [0.035] * 25, 6, tone=0.5, caps=(False, False),
           marks=lambda q: np.where(np.sin((q[..., 0] + q[..., 1]) * 90) > 0.4, -1.2, 0.3))
    p.blob("red", [0, 0.2, 0.02], [0.05, 0.05, 0.05], 6, 3, glow="FFAE4F")
    p.tube("coral", [[0.02, 0.05, 0], [0.05, -0.04, 0.02], [0.03, -0.12, 0]], [0.022, 0.018, 0.005], 4, tone=0.55)


@item(seed=33)
def clear_lens(p):
    n = 10
    ring = [[0.17 * math.sin(t), 0.22 + 0.17 * math.cos(t), 0] for t in (math.tau * i / n for i in range(n + 1))]
    p.tube("wood", ring, [0.03] * (n + 1), 5, tone=0.55, caps=(False, False))
    rim = [vec([0.15 * math.sin(t), 0.22 + 0.15 * math.cos(t), 0]) for t in (math.tau * i / n for i in range(n))]
    for s in (1, -1):
        mid = vec([0, 0.22, 0.05 * s])
        for i in range(n):
            f = [mid, rim[(i + 1) % n], rim[i]]
            p.face("frost", f if s > 0 else f[::-1], grain=(1, 1, 0), tone=0.6 + 0.1 * (i % 3))
    p.face("frost", [[-0.08, 0.25, 0.045], [-0.05, 0.23, 0.05], [-0.01, 0.31, 0.045], [-0.04, 0.33, 0.035]], glow="E8FFF4")
    p.limb("wood", [0, 0.04, 0], [0, -0.14, 0], 0.028, 0.036, 6, tone=0.5)
    p.limb("amber", [0, -0.02, 0], [0, -0.055, 0], 0.045, 0.045, 6, tone=0.7)


@item(seed=34)
def refined_stone(p):
    rows = [[0.0, 0.0], [0.13, 0.14], [0.17, 0.24], [0.11, 0.36]]
    rings = [[[r * math.sin(a), y, r * math.cos(a)] for a in (math.tau * (i + 0.5 * (k % 2)) / 7 for i in range(7))] if r else [[0, 0, 0]]
             for k, (r, y) in enumerate(rows)]
    p.skin("stone", rings, caps=(False, True), tone=0.6)
    p.blob("sap", [0, 0.36, 0], [0.07, 0.05, 0.07], 7, 3, glow="FFC674")


@item(seed=35)
def feather_stone(p):
    rings = [[[0.1 * k * math.sin(a), y, 0.09 * k * math.cos(a)] for a in (math.tau * i / 6 for i in range(6))]
             for k, y in ((0.5, 0.0), (1.0, 0.07), (0.9, 0.17), (0.4, 0.23))]
    p.skin("stone", rings, tone=0.62)
    for s, long, tone in ((-1, 0.36, 0.7), (1, 0.36, 0.7), (-0.45, 0.42, 0.85), (0.45, 0.42, 0.85)):
        d = unit([s, 1.1, -0.1])
        o = vec([0.05 * s, 0.17, 0])
        p.leaf("silk", o, o + d * long, 0.055, up=(0, 0.2, 1), parts=3, tone=tone, bow=0.08)
    p.blob("sap", [0, 0.12, 0.085], [0.035, 0.04, 0.02], 6, 3, glow="FFC674")


# grafts: spells to set into a wand ---------------------------------------------------------------


@item(seed=40)
def graft_light(p):
    # a bud that has opened round its light
    p.tube("leaf", [[0, 0, 0], [0.015, 0.1, 0], [0, 0.2, 0]], [0.034, 0.026, 0.03], 6, tone=0.42)
    for i in range(5):
        a = math.tau * i / 5
        p.leaf("amber", way(a) * 0.02 + [0, 0.18, 0], way(a) * 0.17 + [0, 0.42, 0], 0.07, up=way(a + math.pi, 0.3), parts=3, bow=-0.18, tone=0.68)
    p.blob("amber", [0, 0.3, 0], [0.065, 0.075, 0.065], 7, 4, glow="FFE6A0")
    for s in (-1, 1):
        p.leaf("leaf", [0, 0.07, 0], [0.17 * s, 0.13, 0.04], 0.05, tone=0.55)


@item(seed=41)
def graft_sever(p):
    # a mantis blade of bone on a coral root
    p.tube("coral", [[-0.12, 0, 0], [-0.06, 0.1, 0], [0.0, 0.2, 0]], [0.065, 0.055, 0.045], 6, tone=0.5)
    edge = [vec([0.0, 0.2, 0]), vec([0.03, 0.34, 0]), vec([0.12, 0.45, 0]), vec([0.26, 0.5, 0]), vec([0.4, 0.46, 0])]
    back = [vec([0.0, 0.2, 0]), vec([0.12, 0.27, 0]), vec([0.2, 0.34, 0]), vec([0.3, 0.39, 0]), vec([0.4, 0.46, 0])]
    for i in range(4):
        for s in (1, -1):
            m0, m1 = (edge[i] + back[i]) / 2 + [0, 0, 0.032 * s * (i > 0)], (edge[i + 1] + back[i + 1]) / 2 + [0, 0, 0.032 * s * (i < 3)]
            for f, tone in (([edge[i], m0, m1, edge[i + 1]], 0.5), ([m0, back[i], back[i + 1], m1], 0.9)):
                p.face("pale", f if s > 0 else f[::-1], grain=edge[i + 1] - edge[i], tone=tone)
    for k in range(3):
        o = back[1] * (1 - k / 3) + back[3] * (k / 3)
        p.tube("coral", [o, o + [0.035, -0.055, 0]], [0.018, 0.002], 4, tone=0.6)
    p.blob("red", [-0.03, 0.17, 0.045], [0.035, 0.035, 0.02], 6, 3, glow="FFAE80")


@item(seed=42)
def graft_bind(p):
    # two shoots that have grown round each other
    for s in (0, math.pi):
        pts = [[0.075 * math.cos(s + 1.5 * math.pi * t) * (1 - 0.3 * t), 0.02 + 0.42 * t, 0.075 * math.sin(s + 1.5 * math.pi * t) * (1 - 0.3 * t)]
               for t in (i / 9 for i in range(10))]
        p.tube("wood" if s else "leaf", pts, [0.05 - 0.0035 * i for i in range(10)], 6, tone=0.5)
        e = vec(pts[-1])
        p.leaf("leaf", e, e + way(s + 0.8, 0.5) * 0.18, 0.055, tone=0.65)
    for y in (0.13, 0.29):
        ring = [way(t) * 0.115 + [0, y + 0.012 * math.sin(2 * t), 0] for t in (math.tau * i / 8 for i in range(9))]
        p.tube("amber", ring, [0.018] * 9, 4, tone=0.7, caps=(False, False))
    p.blob("leaf", [0, 0.21, 0.09], [0.035, 0.045, 0.025], 6, 3, glow="C8F08A")


@item(seed=43)
def graft_bolt(p):
    p.tube("coral", [[-0.16, 0.05, 0], [-0.1, 0.09, 0], [0.0, 0.17, 0], [0.06, 0.22, 0]], [0.04, 0.09, 0.085, 0.045], 7, tone=0.5)
    p.tube("pale", [[0.04, 0.2, 0], [0.14, 0.28, 0], [0.32, 0.46, 0]], [0.05, 0.04, 0.002], 5, tone=0.72)
    for a, b in (([-0.05, 0.2, 0], [0.0, 0.36, 0.02]), ([0.05, 0.12, 0], [0.2, 0.13, 0.02])):
        p.tube("coral", [a, b], [0.026, 0.004], 5, tone=0.6)
    p.blob("sap", [-0.03, 0.15, 0.075], [0.045, 0.045, 0.025], 6, 3, glow="FFC674")


@item(seed=44)
def graft_impulse(p):
    # rings that widen, like a horn
    for k, (r, y) in enumerate(((0.05, 0.05), (0.09, 0.14), (0.14, 0.25), (0.2, 0.37))):
        ring = [way(t) * r + [0, y, 0] for t in (math.tau * i / 10 for i in range(11))]
        p.tube("red", ring, [0.02 + 0.005 * k] * 11, 5, tone=0.45 + 0.1 * k, caps=(False, False))
    for i in range(4):
        d = way(math.tau * i / 4 + 0.4)
        p.tube("limb", [[0, 0, 0], d * 0.09 + [0, 0.14, 0], d * 0.14 + [0, 0.25, 0], d * 0.21 + [0, 0.39, 0]], [0.03, 0.022, 0.018, 0.01], 4, tone=0.7)
    p.blob("sap", [0, 0.2, 0], [0.05, 0.05, 0.05], 7, 4, glow="FFAE4F")


@item(seed=45)
def graft_perception(p):
    p.tube("teal", [[0, 0, 0], [0.02, 0.08, 0], [0, 0.15, 0]], [0.04, 0.034, 0.05], 6, tone=0.42)
    n = 8
    for i in range(n):  # an eye with ribs for lashes
        a = math.tau * i / n
        d = vec([math.sin(a), math.cos(a) * 0.72, 0])
        o = vec([0, 0.28, 0])
        p.tube("frost", [o + d * 0.1, o + d * 0.17 + [0, 0, 0.02], o + d * 0.25], [0.024, 0.018, 0.003], 4, tone=0.6 + 0.12 * (i % 2))
    ring = [[0.12 * math.sin(t), 0.28 + 0.09 * math.cos(t), 0] for t in (math.tau * i / 10 for i in range(11))]
    p.tube("teal", ring, [0.026] * 11, 5, tone=0.62, caps=(False, False))
    p.blob("frost", [0, 0.28, 0], [0.09, 0.07, 0.045], 8, 4, glow="CFFFE6")
    p.blob("teal", [0, 0.28, 0.035], [0.026, 0.045, 0.016], 5, 3, tone=0.05)


@item(seed=46)
def graft_gravity(p):
    p.blob("stone", [0, 0.1, 0], [0.16, 0.1, 0.15], 7, 4, 0.12, tone=0.5)
    for i in range(3):
        d = way(math.tau * i / 3 + 0.5)
        p.tube("pale", [d * 0.13 + [0, 0.12, 0], d * 0.17 + [0, 0.24, 0], d * 0.1 + [0, 0.4, 0]], [0.034, 0.028, 0.003], 5, tone=0.6)
    p.blob("sap", [0, 0.29, 0], [0.075, 0.075, 0.075], 7, 4, glow="FFC674")
    for a, y, r in ((1.6, 0.42, 0.022), (3.6, 0.36, 0.026), (5.6, 0.46, 0.018)):  # crumbs that fall toward it
        o = way(a) * 0.13
        p.blob("stone", [o[0], y, o[2]], [r, r, r], 5, 2, tone=0.8)


@item(seed=47)
def graft_sail(p):
    # a shoot whose leaf has filled like a sail
    p.tube("leaf", [[0, 0, 0], [0.03, 0.1, 0], [0.0, 0.24, 0], [-0.06, 0.38, 0], [-0.05, 0.5, 0.0]], [0.045, 0.034, 0.026, 0.017, 0.004], 6, tone=0.5)
    foot, top = vec([0.02, 0.14, 0]), vec([-0.05, 0.49, 0])
    rows = []
    for k in range(5):
        t = k / 4
        wide = 0.27 * math.sin(math.pi * (0.16 + 0.8 * t)) ** 0.8
        at = foot + (top - foot) * t
        rows.append([at, at + [wide * 0.5, 0.0, 0.09 * math.sin(math.pi * t) + 0.03], at + [wide, -0.03, 0.02]])
    for a, b in zip(rows, rows[1:]):
        for i in range(2):
            p.flat("wing", [a[i], a[i + 1], b[i + 1], b[i]], both=True, grain=[1, 0, 0], tone=0.72 - 0.16 * i)
    for r in rows[1:4]:
        p.tube("coral", [r[0], r[1], r[2]], [0.013, 0.01, 0.004], 4, tone=0.55)
    p.leaf("leaf", [0.02, 0.08, 0], [-0.16, 0.2, 0.05], 0.045)
    p.blob("sap", [0.0, 0.17, 0.035], [0.034, 0.034, 0.025], 6, 3, glow="FFC674")


@item(seed=81)
def graft_heavy(p):
    # A stone with the roots pinching it from below.
    p.blob("stone", [0, .18, 0], [.182, .152, .155], 8, 4, .11, tone=.6)
    for s in (-1, 1):
        p.tube("wood", [[0, 0, 0], [s*.13, .054, .05], [s*.18, .16, .08],
                        [s*.145, .24, .085], [s*.1, .26, .075]],
               [.054, .041, .032, .022, 0], 5, tip=True, tone=.66)
        p.tube("amber", [[0, .02, 0], [s*.05, .09, .146], [s*.09, .182, .169],
                         [s*.05, .205, .18]], [.032, .026, .016, 0], 4, tip=True, tone=.7)
    p.blob("sap", [0, .08, .133], [.036, .045, .031], 6, 3, glow="FFD87A")


@item(seed=82)
def graft_wide(p):
    # Two halves peeling outwards, with three seeds between them.
    for s in (-1, 1):
        p.tube("leaf", [[0, 0, 0], [s*.09, .069, 0], [s*.22, .09, .02],
                        [s*.26, .14, .03], [s*.27, .23, .04]],
               [.04, .063, .056, .038, 0], 6, tip=True, tone=.68)
    for x in (-.17, 0, .17):
        p.blob("sap", [x, .31 - abs(x)*.54, 0], [.046, .059, .05], 6, 3, glow="FFE58D")
    p.tube("moss", [[0, -.09, 0], [-.02, 0, 0], [0, .1, 0]], [.018, .055, .025], 5, tone=.6)


@item(seed=83)
def graft_lasting(p):
    p.ring_loft("amber", [([0, y, 0], r, r*.82) for y, r in
                          [(0, .052), (.05, .119), (.16, .15), (.24, .114), (.34, .05), (.48, .004)]],
                9, tone=.54, rough=.04)
    # The flame shows through the front face of the drop.
    p.tube("red", [[0, .046, .079], [.015, .116, .114], [-.021, .19, .104],
                   [.021, .28, .072], [.009, .33, .05]], [.03, .078, .051, .022, 0], 6, tip=True, tone=.83)
    p.tube("sap", [[0, .08, .173], [.01, .13, .18], [-.025, .228, .153]],
           [.016, .04, 0], 6, tip=True, glow="FFF4B1")
    p.tube("pale", [[-.117, .143, .075], [-.091, .224, .07], [-.042, .315, .05]],
           [.006, .014, 0], 4, tip=True, tone=.96)


@item(seed=84)
def graft_frugal(p):
    # A curled lamina, with a bright vein running all the way to its dry tip.
    rows = []
    for i in range(13):
        t = i / 12
        a = -1.43 + 5.45*t
        r = .235 - .148*t
        radial = vec([math.cos(a), math.sin(a), 0])
        mid = radial*r + [0, .22, 0]
        width = .094*math.sin(math.pi*t)**.73
        rows.append([mid + radial*width*s + [0, 0, width*(1-abs(s))] for s in (-1, 0, 1)])
    for a, b in zip(rows, rows[1:]):
        for i in (0, 1):
            p.flat("crust", [a[i], a[i+1], b[i+1], b[i]], both=True, tone=.4+.34*i)
    p.tube("pale", [row[1] for row in rows], [.014]*12 + [0], 4, tip=True, tone=.8)
    p.limb("bark", [-.14, -.04, 0], [.052, 0, 0], .012, .023, 5, tone=.78)


@item(seed=85)
def graft_bloom(p):
    p.tube("moss", [[-.064, 0, 0], [.02, .112, 0], [0, .22, 0]], [.019, .032, .054], 5, tone=.7)
    p.blob("violet", [0, .283, 0], [.118, .145, .11], 7, 4, tone=.61)
    for s in (-1, 1):
        p.tube("leaf", [[0, .127, 0], [s*.083, .22, .054], [s*.107, .3, .054], [s*.139, .37, .04]],
               [.04, .054, .034, 0], 5, tip=True, tone=.59)
    p.tube("coral", [[.019, .214, .096], [-.028, .323, .098], [0, .413, .054], [.063, .48, .009]],
           [.013, .055, .039, 0], 6, tip=True, tone=.84)
    p.blob("sap", [.023, .433, .066], [.021, .036, .022], 5, 3, glow="FFCA75")


# casts: where a line begins ----------------------------------------------------------------------
# Three seeds of one size. They differ in what grows out of them, and none looks the stronger:
# that is up to the wand.


def cast_seed(p, mat, tone, y=.15, k=1.0):
    p.blob(mat, [0, y, 0], vec([.105, .1, .1])*k, 8, 4, .05, tone=tone)
    p.blob("sap", [-.01, y + .005, .097*k], [.03, .038, .018], 6, 3, glow="FFE58D")
    for x, z in ((-1, .3), (.1, .8), (1, .1)):
        p.tube("pale", [[x*.05, y - .07*k, z*.04], [x*.1, y - .13*k, z*.07], [x*.17, y - .16*k, z*.09]],
               [.028, .02, 0], 5, tip=True, tone=.55)


@item(seed=91)
def cast_primary(p):
    # One shoot, straight up: a single broad blade.
    cast_seed(p, "amber", .58)
    p.tube("leaf", [[0, .22, 0], [0, .3, 0]], [.036, .034], 6, tone=.5)
    p.ring_loft("leaf", [([0, y, 0], r, r*.5) for y, r in
                         [(.28, .035), (.36, .1), (.44, .115), (.53, .075), (.64, .004)]], 6, tone=.72)
    p.tube("pale", [[0, .3, .035], [0, .42, .064], [0, .56, .035]], [.008, .013, 0], 4, tip=True, tone=.9)


@item(seed=92)
def cast_secondary(p):
    # Two shoots that arch out and down, one to each side. Upright they would look like Branch.
    cast_seed(p, "red", .5)
    p.tube("coral", [[0, .22, 0], [0, .38, 0]], [.034, .036], 6, tone=.5)
    for s in (-1, 1):
        p.tube("coral", [[0, .36, 0], [s*.045, .52, .01], [s*.12, .59, .02], [s*.18, .5, .03], [s*.195, .35, .03]],
               [.03, .044, .05, .043, 0], 6, tip=True, tone=.78)


@item(seed=93)
def cast_continuous(p):
    # A vine that has grown round, back into its own seed.
    cast_seed(p, "teal", .45, k=.85)
    mid, r = vec([0, .39, 0]), .19
    at = [mid + [r*math.sin(a), -r*math.cos(a), .015*math.sin(3*a)] for a in (math.tau*i/16 for i in range(17))]
    p.tube("frost", at, [.042]*17, 6, tone=.7, caps=(False, False))
    for a in (1.5, 2.7, 3.9, 5.1):
        out = vec([math.sin(a), -math.cos(a), 0])
        along = vec([math.cos(a), math.sin(a), 0])
        p.leaf("frost", mid + out*(r + .025), mid + out*(r + .085) + along*.09, .05, tone=.9)


# stations ---------------------------------------------------------------------------------------


@item("stations", 35, 50, None)
def grafting(p):
    """A workbench that has taken root: a slab held by three legs of root, a clamp of horn
    for the shoot in work, a press of ribs, and a flask that drips."""
    slab = [[1.0, 0.72, 0.42], [1.02, 0.72, -0.34], [0.4, 0.72, -0.55], [-0.5, 0.72, -0.5], [-1.02, 0.72, -0.22], [-0.98, 0.72, 0.4], [-0.2, 0.72, 0.52]]
    slab = slab[::-1]
    slab = [slab[i] for i in range(len(slab))]
    area = sum(slab[i][2] * slab[(i + 1) % 7][0] - slab[i][0] * slab[(i + 1) % 7][2] for i in range(7))
    if area < 0:
        slab = slab[::-1]
    p.chunk("wood", slab, 0.13, 0.97, top="pale", side_tone=0.4, tone=0.34, grain=(1, 0, 0))
    p.face("wood", [vec(q) for q in slab][::-1], tone=0.1, grain=(1, 0, 0))
    for x, z, a in ((-0.75, 0.05, 4.6), (0.72, -0.2, 2.2), (0.6, 0.25, 0.9), (-0.55, -0.3, 3.7)):
        d = way(a)
        p.tube("wood", [[x, 0.78, z], [x * 0.92, 0.48, z * 0.7], vec([x, 0.2, z]) + d * 0.08, vec([x, -0.1, z]) + d * 0.36], [0.13, 0.095, 0.1, 0.05], 6, tone=0.4, rough=0.1)
        p.tube("wood", [vec([x, 0.25, z]) + d * 0.05, vec([x, 0.02, z]) + way(a + 1.1) * 0.3, vec([x, -0.08, z]) + way(a + 1.3) * 0.46], [0.06, 0.05, 0.02], 5, tone=0.35)
    # the clamp: two horns bent over a cut shoot that has begun to sprout
    for s in (-1, 1):
        p.tube("pale", [[0.18 * s - 0.05, 0.84, 0.0], [0.33 * s - 0.05, 1.08, 0], [0.27 * s - 0.05, 1.36, 0], [0.08 * s - 0.05, 1.5, 0]], [0.075, 0.066, 0.045, 0.01], 6, tone=0.55)
        p.limb("amber", [0.18 * s - 0.05, 0.85, 0], [0.24 * s - 0.05, 0.94, 0], 0.095, 0.09, 6, tone=0.62)
    broken(p, [-0.05, 0.84, 0], [-0.03, 1.17, 0], 0.07)
    p.limb("coral", [-0.05, 0.97, 0], [-0.045, 1.03, 0], 0.085, 0.085, 6, tone=0.55)
    p.tube("leaf", [[-0.03, 1.16, 0], [0.0, 1.3, 0.03], [-0.05, 1.4, 0.05]], [0.03, 0.022, 0.012], 5, tone=0.55)
    p.leaf("leaf", [0.0, 1.3, 0.03], [0.17, 1.39, 0.12], 0.06)
    p.blob("leaf", [-0.055, 1.43, 0.055], [0.04, 0.055, 0.04], 6, 3, glow="C8F08A")
    # the flask on its crooked arm: what is extracted drips into a cup
    p.tube("wood", [[0.72, 0.8, -0.16], [0.86, 1.2, -0.2], [0.72, 1.56, -0.12], [0.5, 1.6, -0.02]], [0.06, 0.05, 0.042, 0.03], 6, tone=0.45)
    p.tube("silk", [[0.5, 1.6, -0.02], [0.5, 1.46, -0.02]], [0.012, 0.012], 4, tone=0.9, caps=(False, False))
    p.tube("teal", [[0.5, 1.08, -0.02], [0.5, 1.14, -0.02], [0.5, 1.26, -0.02], [0.5, 1.36, -0.02], [0.5, 1.46, -0.02]], [0.025, 0.1, 0.13, 0.055, 0.05], 8, tone=0.62)
    p.limb("amber", [0.5, 1.37, -0.02], [0.5, 1.41, -0.02], 0.068, 0.068, 8, tone=0.7)
    p.blob("teal", [0.5, 1.02, -0.02], [0.022, 0.035, 0.022], 5, 2, glow="8CF0DC")
    p.tube("pale", [[0.5, 0.84, -0.02], [0.5, 0.88, -0.02], [0.5, 0.96, -0.02]], [0.05, 0.1, 0.12], 8, tone=0.6, caps=(True, False))
    p.face("teal", [vec([0.5, 0.94, -0.02]) + way(t) * 0.105 for t in (math.tau * i / 8 for i in range(8))], tone=0.85)
    # the press for charms: ribs over a stone bowl
    p.tube("stone", [[-0.66, 0.84, 0.05], [-0.66, 0.9, 0.05], [-0.66, 1.0, 0.05]], [0.13, 0.19, 0.2], 9, tone=0.55, caps=(True, False))
    p.face("sap", [vec([-0.66, 0.975, 0.05]) + way(t) * 0.18 for t in (math.tau * i / 9 for i in range(9))], glow="FFAE4F")
    for i in range(4):
        d = way(math.tau * i / 4 + 0.6)
        p.tube("pale", [vec([-0.66, 0.86, 0.05]) + d * 0.2, vec([-0.66, 1.06, 0.05]) + d * 0.26, vec([-0.66, 1.28, 0.05]) + d * 0.1], [0.03, 0.028, 0.02], 5, tone=0.6)
    p.blob("chitin", [-0.66, 1.3, 0.05], [0.12, 0.08, 0.12], 7, 3, tone=0.55)
    # what lies about
    p.tube("silk", [[0.12, 0.86, 0.3], [0.24, 0.87, 0.36], [0.36, 0.86, 0.28], [0.3, 0.86, 0.2]], [0.012] * 4, 4, tone=0.85)
    p.leaf("leaf", [-0.35, 0.86, 0.32], [-0.18, 0.88, 0.42], 0.05)


# The loom's web has its middle at LOOM_HUB and is held by a hoop of LOOM_U metres. The
# interface lays its cells into that hoop: godot/ui/stage.gd has the same numbers.
LOOM_U = 0.6
LOOM_HUB = vec([0, 0.92, 0])
LOOM_CORNERS = [(0, 1.31), (1.04, .87), (1.44, -.17), (1.02, -1.02), (-1.02, -1.02), (-1.44, -.17), (-1.04, .87)]


@item("stations", 100, 51, None)
def loom(p):
    """A seven-sided frame of dark timber with copper straps and brass knobs, on a beam with a
    shuttle. Its threads run to a hoop with the web in it. After the painting of the
    interface in docs/visual/Loom.png; the interface shows this model."""
    u = LOOM_U

    def at(x, y, z=0.0):
        return LOOM_HUB + vec([x * u, y * u, z * u])

    def bar(mat, a, b, w, d, cut=0.35, **how):
        """A timber with its edges cut off."""
        a, b = vec(a), vec(b)
        along = unit(b - a)
        side = unit(np.cross([0, 0, 1], along))
        up = vec([0, 0, 1])
        w, d = w * u, d * u
        c = min(w, d) * cut
        out = [(w, -d + c), (w, d - c), (w - c, d), (-w + c, d), (-w, d - c), (-w, -d + c), (-w + c, -d), (w - c, -d)]
        # against the clock seen from the end
        ring = lambda q: [q + side * x + up * z for x, z in out]
        r0, r1 = ring(a), ring(b)
        if np.dot(np.cross(r0[1] - r0[0], r0[2] - r0[1]), along) < 0:
            r0, r1 = r0[::-1], r1[::-1]
        if mat == "timber":  # dark along both edges, worn on the ridge

            def worn(q, a=a, side=side, w=w):
                x = np.abs((q - a) @ side) / w
                return np.where(x > 0.8, -1.1, 0) + np.where(np.abs(x - 0.45) < 0.07, 0.5, 0)

            how["marks"] = worn
        p.skin(mat, [r0, r1], grain=how.pop("grain", along), **how)

    def rivet(q):
        p.blob("copper", q, [0.018 * u * 1.4] * 2 + [0.02 * u], 6, 3, 0, turn=0, tone=0.95)

    n = 7
    for i in range(n):
        if i == 3:
            continue  # the foot of the frame is the beam
        a, b = at(*LOOM_CORNERS[i]), at(*LOOM_CORNERS[(i + 1) % n])
        d = unit(b - a)
        long = np.linalg.norm(b - a)
        bar("timber", a - d * 0.05 * u, b + d * 0.05 * u, 0.105, 0.12, tone=0.44)
        across = np.cross([0, 0, 1], d)
        for q, s in ((a, 1), (b, -1)):  # copper straps by the corners
            m = q + d * s * 0.2 * u
            bar("copper", m - d * 0.05 * u, m + d * 0.05 * u, 0.13, 0.145, tone=0.46, grain=across)
            for k in (-1, 1):
                rivet(m + across * k * 0.075 * u + vec([0, 0, 0.15 * u]))
        if i in (0, 6):  # silk wound round the upper two
            m = (a + b) / 2
            half = 0.215 * long
            rows = 14
            pts = []
            rad = []
            for k in range(rows * 2 + 1):
                pts.append(m + d * (-half + 2 * half * k / (rows * 2)))
                rad.append((0.168 if k % 2 else 0.152) * u)
            p.tube(
                "thread",
                pts,
                rad,
                10,
                tone=0.74,
                grain=across,
                marks=lambda w, m=m, d=d, half=half, rows=rows: -1.3 * (((w - m) @ d / (2 * half) * rows + 0.5) % 1 < 0.28),
            )
    # turned brass knobs, square to the web: the foot on the wood, the hat toward you
    prof = [(0, 0.07), (0.005, 0.12), (0.04, 0.13), (0.07, 0.085), (0.11, 0.06), (0.17, 0.06), (0.21, 0.1), (0.24, 0.14), (0.285, 0.14), (0.325, 0.1), (0.34, 0.045)]
    for x, y in LOOM_CORNERS:
        q = at(x * 1.06, -1.2, 0.25) if y < -1 else at(x * 0.97, y, 0.115)

        def shine(w, q=q):
            x, y, h = np.moveaxis((w - q) / u, -1, 0)
            r = np.hypot(x, y)
            v = np.interp(h, [0, 0.05, 0.08, 0.17, 0.22, 0.27, 0.34], [0.3, 0.4, -1.3, -1.6, -0.6, 0.2, 0.5])
            hat = h > 0.23
            v = v + hat * (0.9 * np.clip((y - x) / 0.14, -1.4, 1) - 1.1 * (np.abs(r - 0.1) < 0.012))
            return v + 2.2 * hat * (np.hypot(x + 0.045, y - 0.05) < 0.03)

        p.tube("brass", [q + [0, 0, h * u] for h, _ in prof], [r * u for _, r in prof], 12, tone=0.5, marks=shine)
    # threads drawn from the frame to the hoop that the web hangs in
    def edge(a):
        d = vec([math.sin(a), math.cos(a)])
        best = 9
        ring = [vec(c) for c in LOOM_CORNERS]
        for i in range(n):
            u, v = ring[i], ring[(i + 1) % n]
            e = v - u
            det = d[0] * -e[1] + d[1] * e[0]
            if abs(det) < 1e-9:
                continue
            t = (u[0] * -e[1] + u[1] * e[0]) / det
            s = (d[0] * u[1] - d[1] * u[0]) / det
            if t > 0 and -1e-6 <= s <= 1 + 1e-6:
                best = min(best, t)
        return d * (best - 0.03)

    count = 150
    for i in range(count):
        a = math.tau * (i + 0.5) / count
        s = 1 if a < math.pi else -1
        far = edge(a - s * 0.3) if abs(math.sin(a)) > 0.3 or math.cos(a) < 0 else edge(a - s * min(0.3, abs(math.sin(a))))
        near = vec([math.sin(a), math.cos(a)]) * 1.0
        p.limb("thread", at(*far, 0.0), at(*near, 0.03), 0.0095 * u, 0.0095 * u, 3, tone=0.6 if i % 2 else 0.95, caps=(False, False))
    hoop = [at(math.sin(math.tau * i / 28), math.cos(math.tau * i / 28), 0.03) for i in range(29)]
    p.tube("thread", hoop, [0.014 * u] * 29, 4, tone=0.75, caps=(False, False))
    # the web itself
    for k in (0.36, 0.68):
        ring = [at(k * math.sin(math.tau * i / 7), k * math.cos(math.tau * i / 7), 0.03) for i in range(8)]
        p.tube("thread", ring, [0.012 * u] * 8, 4, tone=0.85, caps=(False, False))
    for i in range(7):
        a = math.tau * i / 7
        p.limb(
            "thread",
            at(math.sin(a), math.cos(a), 0.03),
            at(0.1 * math.sin(a), 0.1 * math.cos(a), 0.03),
            0.012 * u,
            0.012 * u,
            4,
            tone=0.85,
            caps=(False, False),
        )
    p.blob("silk", at(0, 0, 0.03), [0.1 * u, 0.1 * u, 0.06 * u], 7, 3, tone=0.6)
    p.blob("silk", at(0, 0, 0.09), [0.045 * u, 0.045 * u, 0.03 * u], 6, 2, glow="94DAC9")
    # spools on hooks
    for s in (-1, 1):
        x = 1.115 * s
        z = 0.17
        ring = [at(x + 0.05 * math.sin(t), 0.43 + 0.055 * math.cos(t), z) for t in (math.tau * i / 8 for i in range(9))]
        p.tube("copper", ring, [0.016 * u] * 9, 5, tone=0.7, caps=(False, False))
        p.limb("copper", at(x, 0.56, z - 0.06), at(x, 0.48, z), 0.018 * u, 0.018 * u, 5, tone=0.6)
        prof = [
            ("copper", [(-0.37, 0.004), (-0.3, 0.045), (-0.25, 0.028), (-0.2, 0.05), (-0.17, 0.05)]),
            ("copper", [(-0.185, 0.1), (-0.13, 0.108)]),
            ("thread", [(-0.13, 0.088), (-0.02, 0.096), (0.1, 0.096), (0.21, 0.088)]),
            ("copper", [(0.21, 0.108), (0.255, 0.1)]),
            ("copper", [(0.25, 0.05), (0.3, 0.035), (0.37, 0.022), (0.39, 0.02)]),
        ]
        for mat, rows in prof:
            p.ring_loft(
                mat,
                [(at(x, h, z), r * u, r * u) for h, r in rows],
                8,
                tone=0.72 if mat == "thread" else 0.55,
                **({"grain": (1, 0, 0)} if mat == "thread" else {})
            )
    # the beam it stands on, and what holds it
    bar("timber", at(-1.17, -1.25), at(1.17, -1.25), 0.18, 0.25, 0.2, tone=0.44)
    for s in (-1, 1):
        full = [(0.18, -0.25), (0.18, 0.25), (-0.18, 0.25), (-0.18, -0.25)]
        r0 = [at(1.17 * s, -1.25 + y, z) for y, z in full]
        r1 = [at(1.26 * s, -1.25 + y * 0.68, z * 0.85) for y, z in full]
        if s > 0:
            r0, r1 = r0[::-1], r1[::-1]
        p.skin("timber", [r0, r1], caps=(False, True), grain=(1, 0, 0), tone=0.42)
    for s in (-1, 1):
        x = 0.87 * s
        bar("copper", at(x - 0.06, -1.25), at(x + 0.06, -1.25), 0.2, 0.27, 0.25, tone=0.55, grain=(0, 1, 0))
        for y in (-1.14, -1.25, -1.36):
            rivet(at(x, y, 0.275))
        for z in (-1, 1):
            p.tube(
                "timber",
                [at(1.05 * s, -1.32, 0.1 * z), at(1.16 * s, -1.47, 0.2 * z), at(1.27 * s, -1.68, 0.34 * z)],
                [0.1 * u, 0.085 * u, 0.03 * u],
                6,
                tone=0.4,
                rough=0.08,
            )

    # the shuttle
    def lens(k, z, h=1.0):
        return [
            at(k * 0.56 * x, -1.14 + k * h * y, z)
            for x, y in (
                (-1, 0),
                (-0.72, -0.062),
                (-0.35, -0.1),
                (0, -0.112),
                (0.35, -0.1),
                (0.72, -0.062),
                (1, 0),
                (0.72, 0.062),
                (0.35, 0.1),
                (0, 0.112),
                (-0.35, 0.1),
                (-0.72, 0.062),
            )
        ]

    p.skin("copper", [lens(0.8, 0.24), lens(1, 0.31), lens(0.97, 0.36), lens(0.72, 0.36, 0.92)], caps=(False, False), grain=(1, 0, 0), tone=0.5)
    p.skin("timber", [lens(0.72, 0.36, 0.92), lens(0.68, 0.3, 0.9)], caps=(False, True), grain=(1, 0, 0), tone=0.12)
    p.limb("brass", at(-0.3, -1.14, 0.34), at(0.3, -1.14, 0.34), 0.02 * u, 0.02 * u, 6, tone=0.6)
    p.tube("sap", [at(-0.14, -1.14, 0.34), at(0, -1.14, 0.34), at(0.14, -1.14, 0.34)], [0.05 * u, 0.056 * u, 0.05 * u], 8, tone=0.46, grain=(0, 1, 0))


if __name__ == "__main__":
    made = [(name, glb.write(f"models/{folder}/{name}.glb", make())) for folder, name, make in MADE]
    if len(sys.argv) > 1:
        glb.sheet(sys.argv[1], made, 7, 260, yaw=0.45, pitch=0.25)
