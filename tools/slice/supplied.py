"""Takes the supplied models out of the two HTML studies and puts them into the game with
their own shapes and textures. Run it with Python's -I, giving the paths:

    python3 -I tools/slice/supplied.py Grove.html Material-study.html [contact sheet.png]

What it changes: Wick loses the scarf, brooch, staff and lantern and gets a neckline and a
wand. The creatures get the bones of the old models, which have the same measures, and
Cradle gets wings. Everything else is as it was.
"""
import base64
import json
import math
import os
import re
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import glb  # noqa: E402
from creature_model import Rig, knee_of, quat  # noqa: E402
from make_beetle import HIP as BEETLE_HIP, LEG, MIDDLE, ROWS, SHOULDER  # noqa: E402
import make_beetle  # noqa: E402
import make_centipede  # noqa: E402
import make_spider  # noqa: E402
from paint import Painter  # noqa: E402


def read(path):
    text = open(path, encoding="utf-8").read()
    return [json.loads(re.search(rf"^const {name}=(.*?);?$", text, re.M).group(1)) for name in ("data", "maps")]


def load(model, maps, skip=()):
    """A model as one mesh, and which part each triangle came from. Glowing colours get a
    texel each in rows below the texture."""
    parts = [(i, p) for i, p in enumerate(model["parts"]) if i not in skip]
    named = next(p for _, p in parts if p[2])
    w, h = named[4], named[5]
    image = np.frombuffer(base64.b64decode(maps[named[2]]), np.uint8).reshape(h, w, 3)
    lights = sorted({tuple(p[1]) for _, p in parts if p[1]})
    extra = np.zeros((4, w, 3), np.uint8)
    for i, c in enumerate(lights):
        extra[:, 4 * i:4 * i + 4] = c
    if lights:
        image = np.vstack([image, extra])
    pos, uv, glows, part = [], [], [], []
    for i, p in parts:
        a = np.frombuffer(base64.b64decode(p[0]), "<f4").reshape(-1, 3, 5)
        pos.append(a[:, :, :3])
        t = a[:, :, 3:].copy()
        if p[1]:
            t[:] = [4 * lights.index(tuple(p[1])) + 2, h + 2]
        uv.append(t)
        glows += [bool(p[1])] * len(a)
        part += [i] * len(a)
    return glb.Mesh(np.concatenate(pos), np.concatenate(uv), image, glows), np.array(part)


def pieces(pos):
    """Which connected piece each triangle is in, numbered in the order they come."""
    key, up = {}, []

    def top(a):
        while up[a] != a:
            up[a] = up[up[a]]
            a = up[a]
        return a

    first = []
    for t in np.round(pos, 4):
        ids = []
        for v in map(tuple, t):
            if v not in key:
                key[v] = len(up)
                up.append(len(up))
            ids.append(key[v])
        for i in ids[1:]:
            up[top(i)] = top(ids[0])
        first.append(ids[0])
    number = {}
    return np.array([number.setdefault(top(i), len(number)) for i in first])


def join(a, b):
    """Both as one mesh, the texture of `b` below that of `a`."""
    w = max(a.image.shape[1], b.image.shape[1])

    def wide(i):
        return np.pad(i, ((0, 0), (0, w - i.shape[1]), (0, 0)))

    return glb.Mesh(np.concatenate([a.pos, b.pos]), np.concatenate([a.uv, b.uv + [0, a.image.shape[0]]]),
                    np.vstack([wide(a.image), wide(b.image)]), np.concatenate([a.glows, b.glows]),
                    np.concatenate([a.bones, b.bones]), np.concatenate([a.sway, b.sway]))


def wick(model, maps, wand):
    """W2 without scarf, brooch, staff and lantern. Bones for the game to pose."""
    gone = {9, 10, 11, 19, 20, 21, 22, 23, 24} | set(range(32, 42))
    mesh, part = load(model, maps, gone)
    rig = Rig()
    rig.bone("root", None, [0, 0, 0])
    rig.bone("body", "root", [0, 0.62, 0])
    rig.bone("head", "body", [0, 0.98, 0])
    rig.bone("charm", "head", [0.42, 1.86, 0])
    rig.bone("pouch", "body", [-0.29, 0.78, -0.05])
    for side, x in (("l", -1), ("r", 1)):
        rig.bone(f"arm_{side}", "body", [0.27 * x, 0.96, 0.0])
        rig.bone(f"foot_{side}", "root", [0.13 * x, 0.5, 0.0])
    rig.bone("wand", "arm_r", [0.43, 0.59, -0.2])
    which = {**{i: "foot" for i in (0, 1)}, **{i: "body" for i in (3, 4, 25, 26)},
             **{i: "head" for i in (5, 6, 7, 12, 13, 14)}, 8: "charm",
             **{i: "arm" for i in (15, 16, 17, 18)}, **{i: "pouch" for i in range(27, 32)}}
    middle = mesh.pos.mean(1)
    for i in range(len(mesh.pos)):
        if part[i] == 2:  # brass: hems at the bottom, ends of hat and charm at the top
            name = "charm" if middle[i][0] > 0.3 and middle[i][1] > 1.3 else (
                "head" if middle[i][1] > 1.1 else "body")
        else:
            name = which[part[i]]
        if name in ("foot", "arm"):
            name += "_r" if middle[i][0] > 0 else "_l"
        mesh.bones[i] = rig.names.index(name)
    # the neckline the scarf had covered: a soft collar standing up round the neck
    p = Painter(39, seed=5)
    body = rig.names.index("body")
    p.bone = body
    p.ring_loft("cloth", [([0, 0.90, 0.0], 0.27, 0.235), ([0, 0.99, 0.0], 0.255, 0.22),
                          ([0, 1.035, 0.005], 0.225, 0.195), ([0, 1.02, 0.005], 0.185, 0.16)],
                sides=10, tone=0.35)
    p.bone = rig.names.index("wand")
    mesh = join(mesh, p.mesh())
    # the wand in the right hand, pointing ahead and up
    held = glb.Mesh(wand.pos.copy(), wand.uv, wand.image, wand.glows)
    lo, hi = held.pos.reshape(-1, 3).min(0), held.pos.reshape(-1, 3).max(0)
    v = (held.pos - [(lo[0] + hi[0]) / 2, lo[1] + 0.24 * (hi[1] - lo[1]), (lo[2] + hi[2]) / 2]) * (0.72 / (hi[1] - lo[1]))
    a = -0.62
    turn = np.array([[1, 0, 0], [0, math.cos(a), -math.sin(a)], [0, math.sin(a), math.cos(a)]])
    held.pos = v @ turn.T + [0.43, 0.59, -0.2]
    held.bones[:] = rig.names.index("wand")
    mesh = join(mesh, held)
    beat = [math.tau * i / 16 for i in range(17)]
    at = {n: i for i, n in enumerate(rig.names)}
    clips = {
        "idle": ([3.2 * i / 16 for i in range(17)], {
            (at["body"], "translation"): [[0, 0.62 + 0.008 * math.sin(a), 0] for a in beat],
            (at["head"], "rotation"): [quat([1, 0, 0], 0.025 * math.sin(a)) for a in beat],
            (at["charm"], "rotation"): [quat([0, 0, 1], 0.12 * math.sin(a)) for a in beat],
            (at["arm_l"], "rotation"): [quat([1, 0, 0], 0.03 * math.sin(a)) for a in beat],
            (at["arm_r"], "rotation"): [quat([1, 0, 0], 0.02 * math.sin(a + 1)) for a in beat],
        }),
        "walk": ([0.72 * i / 16 for i in range(17)], {
            (at["body"], "translation"): [[0, 0.62 + 0.022 * abs(math.sin(a)), 0] for a in beat],
            (at["body"], "rotation"): [quat([0, 0, 1], 0.035 * math.sin(a)) for a in beat],
            (at["head"], "rotation"): [quat([0, 0, 1], -0.03 * math.sin(a)) for a in beat],
            (at["charm"], "rotation"): [quat([1, 0, 0], 0.35 * math.sin(2 * a)) for a in beat],
            (at["pouch"], "rotation"): [quat([1, 0, 0], 0.16 * math.sin(a + 0.6)) for a in beat],
            (at["foot_l"], "rotation"): [quat([1, 0, 0], 0.55 * math.sin(a)) for a in beat],
            (at["foot_r"], "rotation"): [quat([1, 0, 0], -0.55 * math.sin(a)) for a in beat],
            (at["arm_l"], "rotation"): [quat([1, 0, 0], -0.35 * math.sin(a)) for a in beat],
            (at["arm_r"], "rotation"): [quat([1, 0, 0], 0.1 * math.sin(a)) for a in beat],
        }),
    }
    return mesh, rig, clips


def legs_of(rig, count, hip, knee, foot, on):
    for n in range(count):
        rig.bone(f"femur_{n}", on(n), hip(n))
        rig.bone(f"tibia_{n}", f"femur_{n}", knee(n))
        rig.bone(f"foot_{n}", f"tibia_{n}", foot(n))


def spider(model, maps):
    mesh, part = load(model, maps)
    old, _ = make_spider.build()
    rig, piece, at = old, pieces(mesh.pos), {n: i for i, n in enumerate(old.names)}
    first = {i: piece[part == i].min() for i in set(part)}
    middle = mesh.pos.mean(1)
    for i in range(len(mesh.pos)):
        n = piece[i] - first[0]
        name = "body"
        if part[i] == 0 and n >= 3:
            leg, bit = divmod(n - 3, 3)
            name = ("femur_" if bit == 0 else "tibia_") + str(leg)
        elif middle[i][2] > 0.12 and part[i] != 0:
            name = "abdomen"
        elif middle[i][2] < -0.3 or part[i] == 6 or part[i] == 5:
            name = "head"
        mesh.bones[i] = at[name]
    return mesh, rig, make_spider.clips(rig)


def beetle(model, maps):
    mesh, part = load(model, maps)
    rig = Rig()
    rig.bone("root", None, [0, 0, 0])
    rig.bone("body", "root", [0, MIDDLE, 0])
    rig.bone("head", "body", [0, MIDDLE - 0.02, -0.62])
    for side, name in ((-1, "l"), (1, "r")):
        hinge = [side * SHOULDER[0], SHOULDER[1], SHOULDER[2]]
        rig.bone(f"elytron_{name}", "body", hinge)
        rig.bone(f"wing_{name}", "body", [hinge[0], hinge[1] - 0.09, hinge[2] + 0.06])

    def hip(n):
        return [BEETLE_HIP[0] * (-1 if n < 3 else 1), BEETLE_HIP[1], ROWS[n % 3][0]]

    def foot(n):
        return [ROWS[n % 3][1] * (-1 if n < 3 else 1), 0.0, ROWS[n % 3][2]]

    legs_of(rig, 6, hip, lambda n: knee_of(hip(n), foot(n), *LEG), foot, lambda n: "body")
    at = {n: i for i, n in enumerate(rig.names)}
    piece, middle = pieces(mesh.pos), mesh.pos.mean(1)
    first = {i: piece[part == i].min() for i in set(part)}
    for i in range(len(mesh.pos)):
        n = piece[i] - first[part[i]]
        name = "body"
        case = "elytron_r" if middle[i][0] > 0 else "elytron_l"
        if part[i] == 0:
            if n >= 9:
                leg, ball = divmod(n - 9, 2)
                knee = rig.at[at[f"tibia_{leg}"]]
                hips = rig.at[at[f"femur_{leg}"]]
                below = np.dot(middle[i] - knee, np.subtract(knee, hips)) > 0
                name = ("tibia_" if ball or below else "femur_") + str(leg)
            elif n in (1, 2, 5, 8):
                name = "head"
            elif n in (3, 4, 6, 7):
                name = case
        elif part[i] in (3, 4, 5):
            name = "head"
        elif part[i] in (2, 6) or (part[i] == 1 and n > 0):
            name = case
        mesh.bones[i] = at[name]
    # what the study has not: wings under the cases, thin and veined
    p = Painter(31, seed=11)
    for side, name in ((-1, "l"), (1, "r")):
        p.bone = at[f"wing_{name}"]
        x, y, z = rig.at[p.bone]
        edge = [(0.0, 0.0), (0.12, 0.35), (0.16, 0.85), (0.11, 1.3), (0.0, 1.5), (-0.13, 1.25),
                (-0.21, 0.75), (-0.15, 0.25)]
        ring = [[x + side * a, y, z + b] for a, b in edge]
        p.flat("wing", ring, both=True, grain=[0, 0, 1])
        for a, b in ((0, 2), (0, 4), (0, 6)):
            p.limb("chitin", ring[a], ring[b], 0.014, 0.006, sides=4, tone=0.6)
    return join(mesh, p.mesh()), rig, make_beetle.clips(rig)


def centipede(model, maps):
    """It lies in a curve; its twelve parts and its head are turned straight."""
    mesh, part = load(model, maps)
    rig, _ = make_centipede.build()
    at = {n: i for i, n in enumerate(rig.names)}
    piece = pieces(mesh.pos)
    first = {i: piece[part == i].min() for i in set(part)}
    middle = mesh.pos.mean(1)
    count = make_centipede.SEGMENTS
    # where each part lies, from the feet and hips of its two legs
    places = []
    worst = 0.0
    for k in range(count):
        want, have = [], []
        for side in range(2):
            n = 2 * k + side
            leg = mesh.pos[(part == 6) & (piece == first[6] + 2 * n + 1)].reshape(-1, 3)
            foot = leg[leg[:, 1] < 0.004].mean(0)
            want.append(np.subtract(rig.at[at[f"foot_{n}"]], [0, 0, make_centipede.APART * k])[[0, 2]])
            have.append(foot[[0, 2]])
        (a, b), (c, d) = want, have
        turn = math.atan2(*(d - c)) - math.atan2(*(b - a))
        m = np.array([[math.cos(turn), math.sin(turn)], [-math.sin(turn), math.cos(turn)]])
        places.append((m, (c + d) / 2 - m @ ((a + b) / 2)))
        worst = max(worst, abs(np.linalg.norm(d - c) - np.linalg.norm(b - a)))
    print(f"centipede: its feet are at most {1000 * worst:.0f} mm off the old model's")
    eyes = [mesh.pos[(part == 8) & (piece == first[8] + i)].reshape(-1, 3).mean(0)[[0, 2]] for i in (0, 2)]
    way = eyes[1] - eyes[0]
    turn = -math.atan2(way[1], way[0])
    m = np.array([[math.cos(turn), math.sin(turn)], [-math.sin(turn), math.cos(turn)]])
    head = (m, (eyes[0] + eyes[1]) / 2 - m @ np.array([0.0, -0.5]))
    spots = np.array([p[1] for p in places])
    for g in set(piece):
        on = piece == g
        i = part[on][0]
        n = g - first[i]
        mid = middle[on].mean(0)[[0, 2]]
        name, seat = None, None
        if i == 6:
            leg, bit = divmod(n, 2)
            name = ("femur_" if bit == 0 else "tibia_") + str(leg)
            k = leg // 2
        elif (i == 0 and n >= 23) or i in (2, 8) or (i == 1 and n == 15) or (i == 4 and n == 3):
            name, k, seat = "head", 0, head
            if i == 0 and n in (24, 26):
                name = "antenna_l" if n == 24 else "antenna_r"
        else:
            k = int(np.argmin(np.linalg.norm(spots - mid, axis=1)))
            name = "body" if k == 0 else f"segment_{k}"
        m, o = seat or places[k]
        p = mesh.pos[on]
        flat = (p[:, :, [0, 2]] - o) @ m
        p[:, :, 0], p[:, :, 2] = flat[:, :, 0], flat[:, :, 1] + (0 if seat else make_centipede.APART * k)
        mesh.pos[on] = p
        mesh.bones[on] = at[name]
    return mesh, rig, make_centipede.clips(rig)


def scaled(k, mesh, rig, clips):
    """The same creature, `k` times as large."""
    big = Rig()
    big.names, big.parents, big.at = rig.names, rig.parents, [[k * x for x in p] for p in rig.at]
    tracks = {name: (times, {key: [[k * x for x in v] for v in values] if key[1] == "translation" else values
                             for key, values in all_.items()}) for name, (times, all_) in clips.items()}
    return glb.Mesh(mesh.pos * k, mesh.uv, mesh.image, mesh.glows, mesh.bones), big, tracks


def fit(mesh, height=None, width=None, base=True):
    """Its size in metres, standing on y = 0 or around the origin."""
    p = mesh.pos.reshape(-1, 3)
    lo, hi = p.min(0), p.max(0)
    k = height / (hi[1] - lo[1]) if height else width / max(hi[0] - lo[0], hi[2] - lo[2])
    mid = (lo + hi) / 2
    if base:
        mid[1] = lo[1]
    mesh.pos = (mesh.pos - mid) * k
    return mesh


if __name__ == "__main__":
    grove, grove_maps = read(sys.argv[1])
    study, study_maps = read(sys.argv[2])
    named = {m["name"]: m for m in grove}
    made = []
    # what lies on the ground or is held, and what grows as it is: name, metres high
    items = [("Emberfruit", "emberfruit", 0.42), ("Silk spool", "silk", 0.36), ("Ash wand", "ash_wand", 0.8),
             ("Heartwood", "heartwood", 0.3), ("Sap flask", "sap_flask", 0.4), ("Nightcap", "nightcap", 0.4),
             ("Fern", "fern", 0.45)]
    grafts = ["Root", "Fork", "Swift", "Thorn", "Echo", "Silk", "Anchor", "Cut"]
    for name, file, high in items + [(g, "graft_" + g.lower(), 0.36) for g in grafts]:
        mesh, _ = load(named[name], grove_maps)
        made.append((name, glb.write(f"models/items/{file}.glb", fit(mesh, high))))
    wand, _ = load(named["Ash wand"], grove_maps)
    big = spider(study["S2"], study_maps)
    for name, (mesh, rig, clips) in {
        "weaver": scaled(1.5, *big),
        "wick": wick(named["Wick"], grove_maps, wand),
        "spider": spider(study["S2"], study_maps),
        "beetle": beetle(study["B3"], study_maps),
        "centipede": centipede(study["C3"], study_maps),
    }.items():
        made.append((name, glb.write(f"models/creatures/{name}.glb", mesh, rig, clips)))
    if len(sys.argv) > 3:
        glb.sheet(sys.argv[3], made, 6, 300, yaw=0.5)
