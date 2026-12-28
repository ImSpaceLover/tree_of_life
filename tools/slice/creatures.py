"""The two creatures without a supplied model, in the family of those that have one: a
painted shell, dark legs, bone, glowing eyes and one orange thing that hints at their
magic. Run it to write godot/models/creatures/{threadling,feeder}.glb.
"""
import math
import sys

import glb
from creature_model import Rig, add, knee_of, mul, quat
from growths import way
from paint import Painter, unit, vec

# the measures of `Gait::threadling` and `Gait::feeder` in crates/h3-sim
THREAD = dict(hip_y=0.2, hip=0.08, foot=0.47, leg=(0.27, 0.36), azimuth=(34.0, 70.0, 110.0, 150.0))
FEED = dict(hip_y=0.26, hip=0.16, foot=0.5, leg=(0.24, 0.32))


def threadling():
    t = THREAD
    y = t["hip_y"]
    rig = Rig()
    rig.bone("root", None, [0, 0, 0])
    body = rig.bone("body", "root", [0, y, 0])
    head = rig.bone("head", "body", [0, y, -0.08])
    back = rig.bone("abdomen", "body", [0, y + 0.03, 0.08])
    sting = rig.bone("needle", "abdomen", [0, y + 0.3, 0.2])
    p = Painter(60, 71)
    p.bone = body
    p.blob("limb", [0, y, 0], [0.09, 0.065, 0.11], 7, 4, 0.05, tone=0.55)
    p.bone = head
    p.blob("chitin", [0, y + 0.015, -0.12], [0.075, 0.06, 0.07], 7, 4, 0.04, tone=0.5)
    for s in (-1, 1):
        p.blob("sap", [0.032 * s, y + 0.035, -0.178], [0.024, 0.026, 0.016], 6, 3, glow="FFC674")
        p.blob("sap", [0.066 * s, y + 0.045, -0.145], [0.013, 0.014, 0.01], 5, 2, glow="FFC674")
        p.tube("pale", [[0.025 * s, y - 0.02, -0.17], [0.034 * s, y - 0.06, -0.2], [0.016 * s, y - 0.1, -0.19]], [0.015, 0.012, 0.002], 4, tone=0.7)
    # the back rises over the head and ends in a needle
    p.bone = back
    p.tube("violet", [[0, y + 0.02, 0.07], [0, y + 0.06, 0.16], [0, y + 0.17, 0.24], [0, y + 0.29, 0.22]], [0.045, 0.095, 0.1, 0.06], 8, tone=0.38)
    for k, (a, b) in enumerate((((0, y + 0.1, 0.205), (0, y + 0.125, 0.22)), ((0, y + 0.2, 0.243), (0, y + 0.225, 0.24)))):
        p.tube("sap", [a, b], [0.104 - 0.006 * k, 0.1 - 0.012 * k], 8, tone=0.5)
    p.bone = sting
    p.blob("coral", [0, y + 0.31, 0.19], [0.055, 0.055, 0.06], 7, 4, 0.04, tone=0.5)
    p.tube("pale", [[0, y + 0.33, 0.16], [0, y + 0.37, 0.06], [0, y + 0.355, -0.08]], [0.03, 0.022, 0.001], 5, tone=0.75)
    p.blob("sap", [0, y + 0.355, 0.2], [0.03, 0.022, 0.03], 6, 2, glow="FFA34A")
    for n in range(8):
        a = math.radians(t["azimuth"][n % 4])
        d = [(-1 if n < 4 else 1) * math.sin(a), 0.0, -math.cos(a)]
        hip, foot = add([0, y, 0], mul(d, t["hip"])), mul(d, t["foot"])
        knee = knee_of(hip, foot, *t["leg"])
        femur = rig.bone(f"femur_{n}", "body", hip)
        tibia = rig.bone(f"tibia_{n}", f"femur_{n}", knee)
        rig.bone(f"foot_{n}", f"tibia_{n}", foot)
        p.bone = femur
        p.limb("limb", hip, knee, 0.022, 0.017, 5, tone=0.55)
        p.bone = tibia
        p.limb("limb", knee, foot, 0.018, 0.004, 5, tone=0.7)
        p.blob("coral", knee, [0.021, 0.021, 0.021], 5, 2, tone=0.45)
    at = {n: i for i, n in enumerate(rig.names)}
    beat = [math.tau * i / 16 for i in range(17)]
    clips = {}
    for name, seconds, much in (("idle", 2.2, 1.0), ("walk", 0.5, 0.6)):
        clips[name] = ([seconds * i / 16 for i in range(17)], {
            (at["body"], "translation"): [[0, y + 0.006 * math.sin(a), 0] for a in beat],
            (at["abdomen"], "rotation"): [quat([1, 0, 0], 0.09 * much * math.sin(a)) for a in beat],
            (at["needle"], "rotation"): [quat([1, 0, 0], 0.16 * much * math.sin(a + 0.8)) for a in beat]})
    return p.mesh(), rig, clips


def feeder():
    """It stands on six short legs and holds a fan of combs into the currents."""
    t = FEED
    y = t["hip_y"]
    rig = Rig()
    rig.bone("root", None, [0, 0, 0])
    body = rig.bone("body", "root", [0, y, 0])
    neck = rig.bone("neck", "body", [0, 0.55, 0.02])
    head = rig.bone("head", "neck", [0, 1.12, -0.04])
    p = Painter(39, 72)
    p.bone = body
    p.tube("chitin", [[0, 0.12, 0], [0, 0.2, 0], [0, 0.36, 0], [0, 0.52, 0.02], [0, 0.6, 0.02]], [0.1, 0.23, 0.25, 0.16, 0.1], 9, tone=0.5)
    for k in range(7):  # a skirt of plates
        a = math.tau * k / 7
        d = way(a)
        p.leaf("teal", d * 0.13 + [0, 0.5, 0.02], d * 0.33 + [0, 0.2, 0], 0.13, up=d + [0, 0.5, 0], parts=3, tone=0.32, under="limb")
    p.bone = neck
    p.tube("teal", [[0, 0.54, 0.02], [0, 0.72, 0.06], [0, 0.95, 0.03], [0, 1.14, -0.04]], [0.1, 0.085, 0.07, 0.085], 7, tone=0.38, caps=(False, False))
    for z, h, r in ((0.05, 0.68, 0.098), (0.05, 0.84, 0.09), (0.025, 0.99, 0.084)):
        p.tube("sap", [[0, h, z], [0, h + 0.035, z]], [r, r], 7, tone=0.45)
    p.bone = head
    p.blob("chitin", [0, 1.2, -0.05], [0.15, 0.13, 0.15], 8, 5, 0.04, tone=0.52)
    p.blob("frost", [0, 1.21, -0.17], [0.075, 0.075, 0.045], 8, 4, glow="CFFFE6")
    p.blob("teal", [0, 1.21, -0.205], [0.022, 0.045, 0.018], 5, 3, tone=0.05)
    ring = [[0.092 * math.sin(a), 1.21 + 0.092 * math.cos(a), -0.165] for a in (math.tau * i / 9 for i in range(10))]
    p.tube("sap", ring, [0.022] * 10, 5, tone=0.55, caps=(False, False))
    for s in (-1, 1):
        p.blob("sap", [0.12 * s, 1.27, -0.12], [0.022, 0.024, 0.018], 5, 2, glow="FFC674")
    # seven combs, spread like a hand; each a rib with teeth on both sides
    for k in range(7):
        a = -1.35 + 2.7 * k / 6
        o = vec([0.1 * math.sin(a), 1.25 + 0.07 * math.cos(a), 0.03])
        p.bone = rig.bone(f"comb_{k}", "head", list(o))
        d = vec([math.sin(a), math.cos(a), 0.12])
        long = 0.78 - 0.1 * abs(k - 3)
        pts = [o, o + d * long * 0.4 + [0, 0, 0.05], o + d * long * 0.8 + [0, 0, 0.02], o + d * long + [0, 0, -0.08]]
        p.tube("teal", pts, [0.03, 0.024, 0.016, 0.004], 5, tone=0.45, caps=(False, False))
        side = vec([math.cos(a), -math.sin(a), 0])
        for j in range(8):
            u = 0.2 + 0.75 * j / 7
            c = o + d * long * u + [0, 0, 0.05 * math.sin(math.pi * u) - 0.05 * max(0, u - 0.7)]
            w = 0.15 * math.sin(math.pi * min(1.0, 0.25 + 0.75 * u)) + 0.02
            for s in (-1, 1):
                tip = c + side * s * w + d * 0.06
                p.flat("frost", [c - d * 0.016, tip, c + d * 0.02] if s > 0 else [c + d * 0.02, tip, c - d * 0.016], both=True, grain=side,
                       tone=0.55 + 0.05 * (j % 3))
        p.blob("sap", pts[-1], [0.018, 0.022, 0.018], 5, 2, glow="FFC674")
    for n in range(6):
        a = math.radians((35.0, 90.0, 145.0)[n % 3])
        d = [(-1 if n < 3 else 1) * math.sin(a), 0.0, -math.cos(a)]
        hip, foot = add([0, y, 0], mul(d, t["hip"])), mul(d, t["foot"])
        knee = knee_of(hip, foot, *t["leg"])
        femur = rig.bone(f"femur_{n}", "body", hip)
        tibia = rig.bone(f"tibia_{n}", f"femur_{n}", knee)
        rig.bone(f"foot_{n}", f"tibia_{n}", foot)
        p.bone = femur
        p.limb("limb", hip, knee, 0.045, 0.034, 6, tone=0.55)
        p.bone = tibia
        p.limb("limb", knee, foot, 0.036, 0.01, 6, tone=0.65)
        p.blob("chitin", knee, [0.042, 0.042, 0.042], 6, 3, tone=0.55)
    at = {n: i for i, n in enumerate(rig.names)}
    beat = [math.tau * i / 16 for i in range(17)]
    combs = [(k, (k - 3) / 3) for k in range(7)]
    clips = {
        # it sways, and the fan ripples; when it walks, the fan is folded
        "idle": ([5.0 * i / 16 for i in range(17)], {
            (at["neck"], "rotation"): [quat([0, 0, 1], 0.06 * math.sin(a)) for a in beat],
            (at["head"], "rotation"): [quat([1, 0, 0], 0.05 * math.sin(a + 1)) for a in beat],
            **{(at[f"comb_{k}"], "rotation"): [quat([1, 0, 0], 0.13 * math.sin(a - 0.7 * k)) for a in beat] for k, _ in combs}}),
        "walk": ([1.2 * i / 16 for i in range(17)], {
            (at["neck"], "rotation"): [quat([1, 0, 0], 0.12 + 0.03 * math.sin(a)) for a in beat],
            (at["head"], "rotation"): [quat([1, 0, 0], -0.1 + 0.03 * math.sin(a)) for a in beat],
            **{(at[f"comb_{k}"], "rotation"): [quat([0, 0, 1], 1.25 * s + 0.02 * math.sin(a)) for a in beat] for k, s in combs}}),
    }
    return p.mesh(), rig, clips


if __name__ == "__main__":
    made = [(f.__name__, glb.write(f"models/creatures/{f.__name__}.glb", *f())) for f in (threadling, feeder)]
    if len(sys.argv) > 1:
        glb.sheet(sys.argv[1], made, 2, 420)
