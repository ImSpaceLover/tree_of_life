#!/usr/bin/env python3
"""Build godot/models/proto_beetle.glb, the prototype rhinoceros beetle. Only needs Python.

    python3 tools/make_beetle.py

Bones: root > body > head, elytron_l/r (the wing cases) and wing_l/r, hinged at the shoulders,
and three legs a side, left then right, front to back. The wings point back at their full length;
the game folds them (godot/creatures/rig.gd).
The measures are those of `Gait::beetle` in crates/h3-sim/src/walker/gaits.rs.
"""
import math

from creature_model import Rig, Surface, add, cross, knee_of, quat, sub, unit, write

MIDDLE = 0.55  # of the body, above the ground
HIP = (0.26, 0.36)  # out from the middle, above the ground
ROWS = [(-0.3, 0.62, -0.62), (0.0, 0.78, 0.05), (0.28, 0.66, 0.68)]  # hip z, foot x, foot z
LEG = (0.54, 0.64)  # upper and lower leg
SHOULDER = (0.07, 0.86, -0.08)  # where wings and their cases turn


def dome(surface, side, bone):
    """One wing case: a quarter of an egg, seen from outside and inside."""
    mid, size = [0.0, MIDDLE, 0.36], [0.43, 0.38, 0.66]
    along, round_ = 9, 6

    def at(i, j, k):
        t = math.pi * (0.16 + 0.84 * i / along)
        u = math.pi / 2 * (1.06 - 1.2 * j / round_)
        r = math.sin(t) ** 0.8
        return add(mid, [side * (0.006 + math.cos(u) * r * size[0] * k), math.sin(u) * r * size[1] * k,
                         -math.cos(t) * size[2] * k])

    for k, out in ((1.0, 1.0), (0.96, -1.0)):
        for i in range(along):
            for j in range(round_):
                a, b, c, d = at(i, j, k), at(i + 1, j, k), at(i + 1, j + 1, k), at(i, j + 1, k)
                for p, q, r in ((a, b, c), (a, c, d)):
                    n = cross(sub(q, p), sub(r, p))
                    away = sub(p, mid)
                    if sum(x * y for x, y in zip(n, away)) * out < 0:
                        q, r = r, q
                    if sum(x * x for x in n) > 1e-14:
                        surface.tri(p, q, r, bone)


def wing(skin, veins, side, bone):
    """A wing, pointing back from the shoulder; thin, so both sides are drawn."""
    x, y, z = side * SHOULDER[0], SHOULDER[1] - 0.05, SHOULDER[2]
    edge = [(0.0, 0.0), (0.12, 0.35), (0.16, 0.85), (0.11, 1.3), (0.0, 1.5), (-0.13, 1.25), (-0.21, 0.75),
            (-0.15, 0.25)]
    points = [[x + side * a, y, z + b] for a, b in edge]
    for i in range(1, len(points) - 1):
        skin.tri(points[0], points[i], points[i + 1], bone)
        skin.tri(points[0], points[i + 1], points[i], bone)
    for a, b in ((points[0], points[2]), (points[2], points[4]), (points[0], points[6])):
        veins.limb(a, b, 0.012, 0.006, bone, 4, 1.0)


def horn(surface, points, radii, bone):
    for a, b, ra, rb in zip(points, points[1:], radii, radii[1:]):
        surface.limb(a, b, ra, rb, bone, 7, 1.0)


def build():
    rig = Rig()
    rig.bone("root", None, [0, 0, 0])
    body = rig.bone("body", "root", [0, MIDDLE, 0])
    head = rig.bone("head", "body", [0, MIDDLE - 0.02, -0.62])
    shell, dark, fur, skin, eyes = Surface(), Surface(), Surface(), Surface(), Surface()
    # belly, chest and the fur between them
    fur.ball([0, MIDDLE - 0.05, 0.34], [0.36, 0.24, 0.58], body, 12, 8)
    fur.ball([0, MIDDLE - 0.02, -0.18], [0.3, 0.24, 0.2], body, 10, 6)
    shell.ball([0, MIDDLE + 0.06, -0.38], [0.38, 0.32, 0.31], body, 14, 9)
    dark.ball([0, MIDDLE - 0.04, -0.68], [0.17, 0.13, 0.18], head, 10, 6)
    # the long horn, up and forward from the head, forked at the tip; and a short one behind
    y = MIDDLE
    horn(dark, [[0, y, -0.76], [0, y + 0.12, -1.0], [0, y + 0.34, -1.16], [0, y + 0.56, -1.16]],
         [0.075, 0.06, 0.045, 0.032], head)
    for side in (-1, 1):
        horn(dark, [[0, y + 0.54, -1.16], [side * 0.07, y + 0.66, -1.1], [side * 0.12, y + 0.7, -1.0]],
             [0.032, 0.022, 0.006], head)
        horn(dark, [[0, y + 0.3, -0.56], [side * 0.05, y + 0.4, -0.72], [side * 0.08, y + 0.4, -0.84]],
             [0.05, 0.032, 0.008], body)
        eyes.ball([side * 0.14, y, -0.74], [0.035, 0.035, 0.04], head, 7, 5)
        stalk = [side * 0.12, y - 0.07, -0.8]
        tip = [side * 0.27, y - 0.09, -0.9]
        dark.limb(stalk, tip, 0.014, 0.012, head, 4)
        fur.ball(tip, [0.045, 0.02, 0.03], head, 6, 4)
    for side, name in ((-1, "l"), (1, "r")):
        hinge = [side * SHOULDER[0], SHOULDER[1], SHOULDER[2]]
        dome(shell, side, rig.bone(f"elytron_{name}", "body", hinge))
        wing(skin, dark, side, rig.bone(f"wing_{name}", "body", [hinge[0], hinge[1] - 0.05, hinge[2]]))
    for n in range(6):
        side = -1.0 if n < 3 else 1.0
        hip_z, foot_x, foot_z = ROWS[n % 3]
        hip = [HIP[0] * side, HIP[1], hip_z]
        foot = [foot_x * side, 0.0, foot_z]
        knee = knee_of(hip, foot, *LEG)
        femur = rig.bone(f"femur_{n}", "body", hip)
        tibia = rig.bone(f"tibia_{n}", f"femur_{n}", knee)
        rig.bone(f"foot_{n}", f"tibia_{n}", foot)
        dark.limb(hip, knee, 0.066, 0.05, femur, 6)
        dark.ball(knee, [0.055, 0.055, 0.055], tibia, 6, 4)
        dark.limb(knee, foot, 0.05, 0.012, tibia, 6)
        # spurs on the outside of the lower leg
        down = sub(foot, knee)
        out = unit(cross([down[2], 0.0, -down[0]], down))
        for t in (0.45, 0.62, 0.78):
            p = add(knee, [t * x for x in down])
            tip = add(p, [0.09 * o + 0.05 * d for o, d in zip(out, unit(down))])
            dark.limb(p, tip, 0.018, 0.003, tibia, 4, 1.0)
    return rig, [
        (shell, {"name": "shell", "pbrMetallicRoughness": {"baseColorFactor": [0.20, 0.055, 0.03, 1]}}),
        (dark, {"name": "dark", "pbrMetallicRoughness": {"baseColorFactor": [0.045, 0.03, 0.035, 1]}}),
        (fur, {"name": "fur", "pbrMetallicRoughness": {"baseColorFactor": [0.62, 0.33, 0.10, 1]}}),
        (skin, {"name": "wings", "pbrMetallicRoughness": {"baseColorFactor": [0.80, 0.66, 0.42, 1]}}),
        (eyes, {"name": "eyes", "pbrMetallicRoughness": {"baseColorFactor": [0, 0, 0, 1]},
                "emissiveFactor": [0.35, 0.8, 1.0]}),
    ]


def clips(rig):
    """It breathes, and rocks as it walks. Legs and wings follow the walker."""
    out = {}
    for name, seconds, bob, rock in (("idle", 2.4, 0.01, 0.0), ("walk", 0.9, 0.018, 0.03)):
        times = [seconds * i / 16 for i in range(17)]
        turn = [math.tau * i / 16 for i in range(17)]
        out[name] = (times, {
            (rig.names.index("body"), "translation"):
                [[0, MIDDLE + bob * math.sin((1 if name == "idle" else 2) * a), 0] for a in turn],
            (rig.names.index("body"), "rotation"): [quat([0, 0, 1], rock * math.sin(a)) for a in turn],
            (rig.names.index("head"), "rotation"): [quat([1, 0, 0], 0.05 * math.sin(a)) for a in turn],
        })
    return out


if __name__ == "__main__":
    made, surfaces = build()
    write("beetle", made, surfaces, clips(made))
