#!/usr/bin/env python3
"""The bones and the walk of the spider, for the model `tools/slice/supplied.py` makes. Only
needs Python. Run by itself it writes a draft, godot/models/proto_spider.glb:
    python3 tools/make_spider.py

Metres, y up, facing -z, feet on y = 0. Bones, all with unrotated rest poses:

    root > body > head, abdomen, and per leg (0-3 left front to back, 4-7 right)
           femur_N > tibia_N > foot_N     (foot_N sits at the tip of the leg)

Clips: `idle` (breathing) and `walk` (alternating tetrapod, in place).
"""
import math

from creature_model import Rig, Surface, add, cross, mul, qmul, quat, write

HIP_Y = 0.42  # height of the hips above the ground
HIP_OUT = 0.17  # hips from the body's middle
KNEE = (0.44, 0.34)  # knee from the hip: outward, up
FOOT_OUT = 0.98  # foot from the body's middle
AZIMUTH = [38.0, 72.0, 108.0, 146.0]  # legs' directions, degrees from straight ahead
WALK_S = 0.8  # seconds per step cycle


def leg_direction(n):
    a = math.radians(AZIMUTH[n % 4])
    side = -1.0 if n < 4 else 1.0
    return [side * math.sin(a), 0.0, -math.cos(a)]


def build():
    rig = Rig()
    rig.bone("root", None, [0, 0, 0])
    body = rig.bone("body", "root", [0, HIP_Y, 0])
    head = rig.bone("head", "body", [0, HIP_Y + 0.02, -0.16])
    abdomen = rig.bone("abdomen", "body", [0, HIP_Y + 0.05, 0.16])
    shell, joints, eyes = Surface(), Surface(), Surface()
    shell.ball([0, HIP_Y, 0], [0.19, 0.12, 0.22], body)
    shell.ball([0, HIP_Y + 0.02, -0.22], [0.13, 0.10, 0.12], head)
    shell.ball([0, HIP_Y + 0.12, 0.42], [0.25, 0.22, 0.32], abdomen, 10, 8)
    joints.ball([0, HIP_Y + 0.31, 0.42], [0.07, 0.045, 0.2], abdomen, 6, 4)
    for x, y, s in [(0.045, 0.07, 0.03), (0.095, 0.05, 0.022), (0.03, 0.105, 0.018)]:
        for side in (-1, 1):
            eyes.ball([side * x, HIP_Y + y, -0.315 + 0.4 * x], [s, s, s], head, 6, 4)
    for side in (-1, 1):  # fangs
        top = [side * 0.045, HIP_Y - 0.03, -0.31]
        joints.limb(top, add(top, [side * -0.015, -0.13, -0.03]), 0.024, 0.006, head, 5)
    for n in range(8):
        d = leg_direction(n)
        hip = add([0, HIP_Y, 0], mul(d, HIP_OUT))
        knee = add(add(hip, mul(d, KNEE[0])), [0, KNEE[1], 0])
        foot = mul(d, FOOT_OUT)
        femur = rig.bone(f"femur_{n}", "body", hip)
        tibia = rig.bone(f"tibia_{n}", f"femur_{n}", knee)
        rig.bone(f"foot_{n}", f"tibia_{n}", foot)
        shell.limb(hip, knee, 0.042, 0.032, femur)
        joints.ball(knee, [0.043, 0.043, 0.043], tibia, 6, 4)
        shell.limb(knee, foot, 0.032, 0.008, tibia)
    return rig, [
        (shell, {"name": "shell", "pbrMetallicRoughness": {"baseColorFactor": [0.16, 0.10, 0.15, 1]}}),
        (joints, {"name": "joints", "pbrMetallicRoughness": {"baseColorFactor": [0.55, 0.23, 0.05, 1]}}),
        (eyes, {"name": "eyes", "pbrMetallicRoughness": {"baseColorFactor": [0, 0, 0, 1]},
                "emissiveFactor": [0.55, 1.0, 0.35]}),
    ]


def clips(rig):
    """name -> (times, {(bone, path): values})"""
    def index(name):
        return rig.names.index(name)

    out = {}
    times = [i * 0.25 for i in range(9)]
    out["idle"] = (times, {
        (index("abdomen"), "rotation"): [quat([1, 0, 0], 0.05 * math.sin(math.tau * t / 2)) for t in times],
        (index("body"), "translation"): [[0, HIP_Y + 0.008 * math.sin(math.tau * t / 2), 0] for t in times],
    })
    steps = 16
    times = [WALK_S * i / steps for i in range(steps + 1)]
    tracks = {
        (index("body"), "translation"): [[0, HIP_Y + 0.012 * math.cos(2 * math.tau * i / steps), 0]
                                         for i in range(steps + 1)],
        (index("abdomen"), "rotation"): [quat([0, 1, 0], 0.06 * math.sin(math.tau * i / steps))
                                         for i in range(steps + 1)],
    }
    for n in range(8):
        d = leg_direction(n)
        side = -1.0 if n < 4 else 1.0
        phase = 0.0 if (n % 4 + (n // 4)) % 2 == 0 else 0.5  # neighbours alternate
        lift_axis = cross(d, [0, 1, 0])
        keys = []
        for i in range(steps + 1):
            p = (i / steps + phase) % 1.0
            if p < 0.5:  # on the ground, pushed back
                swing, lift = 1.0 - 4.0 * p, 0.0
            else:  # in the air, brought forward
                q = (p - 0.5) * 2.0
                swing, lift = -math.cos(math.pi * q), math.sin(math.pi * q)
            keys.append(qmul(quat([0, 1, 0], side * 0.28 * swing), quat(lift_axis, 0.35 * lift)))
        tracks[(index(f"femur_{n}"), "rotation")] = keys
    out["walk"] = (times, tracks)
    return out


if __name__ == "__main__":
    rig, surfaces = build()
    write("spider", rig, surfaces, clips(rig))
