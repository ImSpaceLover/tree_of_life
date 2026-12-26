#!/usr/bin/env python3
"""Build godot/models/proto_centipede.glb, the prototype centipede. Only needs Python.

    python3 tools/make_centipede.py

Bones: root > body (the first part) > head > antenna_l, antenna_r; segment_1 to segment_11
under root; two legs on each part, left then right, front to back. The measures are those of
`Gait::centipede` in crates/h3-sim/src/walker/gaits.rs.
"""
import math

from creature_model import Rig, Surface, add, knee_of, quat, write

SEGMENTS = 12
APART = 0.4  # from one part to the next
HIP = (0.27, 0.2)  # out from the middle, above the ground
FOOT_OUT = 0.5
LEG = (0.24, 0.32)  # upper and lower leg
MIDDLE = 0.26  # of the body, above the ground


def build():
    rig = Rig()
    rig.bone("root", None, [0, 0, 0])
    plates, joints, legs, eyes = Surface(), Surface(), Surface(), Surface()
    parts = []
    for k in range(SEGMENTS):
        z = APART * k
        part = rig.bone("body" if k == 0 else f"segment_{k}", "root", [0, 0, z])
        parts.append(part)
        # broadest a third of the way back, tapering to the tail; long and short plates in turn
        wide = 1.0 - 0.45 * max(0.0, (k - 4) / (SEGMENTS - 5)) ** 1.6 - 0.05 * max(0, 2 - k)
        long = 0.27 if k % 2 == 0 else 0.235
        plates.ball([0, MIDDLE + 0.03, z], [0.37 * wide, 0.17 * wide, long], part, 14, 8)
        joints.ball([0, MIDDLE - 0.03, z + 0.03], [0.32 * wide, 0.15 * wide, 0.3], part, 10, 6)
        # a ridge down each side of the back
        for side in (-1, 1):
            plates.ball([side * 0.17 * wide, MIDDLE + 0.155 * wide, z + 0.03], [0.05, 0.035, 0.17], part, 6, 4)
    head = rig.bone("head", "body", [0, MIDDLE, -0.18])
    y = MIDDLE
    plates.ball([0, y + 0.01, -0.36], [0.3, 0.145, 0.24], head, 14, 8)
    for side, name in ((-1, "l"), (1, "r")):
        for x, z in ((0.17, -0.51), (0.215, -0.46), (0.245, -0.4)):
            eyes.ball([side * x, y + 0.08, z], [0.03, 0.028, 0.03], head, 6, 4)
        # the jaws: thick, reaching forward and closing in front of the head
        bend = [side * 0.29, y - 0.12, -0.56]
        legs.limb([side * 0.2, y - 0.07, -0.3], bend, 0.085, 0.065, head, 7)
        legs.limb(bend, [side * 0.05, y - 0.15, -0.76], 0.062, 0.01, head, 7)
        root = [side * 0.1, y + 0.08, -0.55]
        antenna = rig.bone(f"antenna_{name}", "head", root)
        points = [root]
        for i in range(1, 6):
            t = i / 5
            points.append(add(root, [side * 0.42 * t ** 1.3, 0.12 * math.sin(2.4 * t), -0.5 * t]))
        for i, (a, b) in enumerate(zip(points, points[1:])):
            legs.limb(a, b, 0.026 - 0.004 * i, 0.022 - 0.004 * i, antenna, 5, 1.0)
        # two short spikes at the end
        z = APART * (SEGMENTS - 1)
        legs.limb([side * 0.09, y, z + 0.2], [side * 0.2, y + 0.02, z + 0.62], 0.04, 0.006, parts[-1], 6)
    for n in range(2 * SEGMENTS):
        k, side = n // 2, (-1.0, 1.0)[n % 2]
        z = APART * k
        hip = [HIP[0] * side, HIP[1], z]
        foot = [FOOT_OUT * side, 0.0, z - 0.06 + 0.14 * k / (SEGMENTS - 1)]
        knee = knee_of(hip, foot, *LEG)
        femur = rig.bone(f"femur_{n}", rig.names[parts[k]], hip)
        tibia = rig.bone(f"tibia_{n}", f"femur_{n}", knee)
        rig.bone(f"foot_{n}", f"tibia_{n}", foot)
        legs.limb(hip, knee, 0.04, 0.03, femur, 5)
        legs.limb(knee, foot, 0.03, 0.006, tibia, 5)
    return rig, [
        (plates, {"name": "plates", "pbrMetallicRoughness": {"baseColorFactor": [0.32, 0.07, 0.04, 1]}}),
        (joints, {"name": "joints", "pbrMetallicRoughness": {"baseColorFactor": [0.11, 0.05, 0.05, 1]}}),
        (legs, {"name": "legs", "pbrMetallicRoughness": {"baseColorFactor": [0.78, 0.42, 0.08, 1]}}),
        (eyes, {"name": "eyes", "pbrMetallicRoughness": {"baseColorFactor": [0, 0, 0, 1]},
                "emissiveFactor": [1.0, 0.55, 0.15]}),
    ]


def clips(rig):
    """The feelers feel their way; everything else follows the walker."""
    out = {}
    for name, seconds, wide in (("idle", 3.0, 0.14), ("walk", 0.7, 0.24)):
        times = [seconds * i / 16 for i in range(17)]
        tracks = {}
        for side, bone in ((-1.0, "antenna_l"), (1.0, "antenna_r")):
            keys = []
            for i in range(17):
                a = math.tau * i / 16 + (0.0 if side < 0 else 2.0)
                keys.append(quat([0, 1, 0], wide * math.sin(a)))
            keys[-1] = keys[0]
            tracks[(rig.names.index(bone), "rotation")] = keys
        out[name] = (times, tracks)
    return out


if __name__ == "__main__":
    made, surfaces = build()
    write("centipede", made, surfaces, clips(made))
