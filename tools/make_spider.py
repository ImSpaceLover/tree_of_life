#!/usr/bin/env python3
"""Build godot/models/proto_spider.glb, the prototype spider. Only needs Python.

    python3 tools/make_spider.py

Metres, y up, facing -z, feet on y = 0. Bones, all with unrotated rest poses:

    root > body > head, abdomen, and per leg (0-3 left front to back, 4-7 right)
           femur_N > tibia_N > foot_N     (foot_N sits at the tip of the leg)

Clips: `idle` (breathing) and `walk` (alternating tetrapod, in place).
"""
import json
import math
import os
import struct

HIP_Y = 0.42  # height of the hips above the ground
HIP_OUT = 0.17  # hips from the body's middle
KNEE = (0.44, 0.34)  # knee from the hip: outward, up
FOOT_OUT = 0.98  # foot from the body's middle
AZIMUTH = [38.0, 72.0, 108.0, 146.0]  # legs' directions, degrees from straight ahead
WALK_S = 0.8  # seconds per step cycle


def add(a, b):
    return [x + y for x, y in zip(a, b)]


def sub(a, b):
    return [x - y for x, y in zip(a, b)]


def mul(a, s):
    return [x * s for x in a]


def cross(a, b):
    return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]


def unit(a):
    n = math.sqrt(sum(x * x for x in a)) or 1.0
    return [x / n for x in a]


def leg_direction(n):
    a = math.radians(AZIMUTH[n % 4])
    side = -1.0 if n < 4 else 1.0
    return [side * math.sin(a), 0.0, -math.cos(a)]


class Rig:
    def __init__(self):
        self.names, self.parents, self.at = [], [], []

    def bone(self, name, parent, at):
        self.names.append(name)
        self.parents.append(self.names.index(parent) if parent else None)
        self.at.append(at)
        return len(self.names) - 1


class Surface:
    """Triangles with one normal per face, each vertex following one bone."""

    def __init__(self):
        self.pos, self.nor, self.bone = [], [], []

    def tri(self, a, b, c, bone):
        n = unit(cross(sub(b, a), sub(c, a)))
        for p in (a, b, c):
            self.pos.append(p)
            self.nor.append(n)
            self.bone.append(bone)

    def rings(self, rings, bone):
        """Skin closed rings of points; the first and last are caps' single points."""
        for lo, hi in zip(rings, rings[1:]):
            n = max(len(lo), len(hi))
            for i in range(n):
                a, b = lo[i % len(lo)], lo[(i + 1) % len(lo)]
                c, d = hi[i % len(hi)], hi[(i + 1) % len(hi)]
                if len(lo) > 1:
                    self.tri(a, b, d, bone)
                if len(hi) > 1:
                    self.tri(a, d, c, bone)

    def ball(self, at, size, bone, sides=8, stacks=6):
        rings = []
        for k in range(stacks + 1):
            t = math.pi * k / stacks
            if k in (0, stacks):
                rings.append([add(at, [0, 0, -math.cos(t) * size[2]])])
                continue
            rings.append([
                add(at, [math.sin(t) * math.cos(u) * size[0], math.sin(t) * math.sin(u) * size[1],
                         -math.cos(t) * size[2]])
                for u in (math.tau * i / sides for i in range(sides))
            ])
        self.rings(rings, bone)

    def limb(self, a, b, ra, rb, bone, sides=6, bulge=1.25):
        """A tapered limb from a to b, thickest a third of the way along."""
        along = unit(sub(b, a))
        side = unit(cross([0.0, 1.0, 0.0] if abs(along[1]) < 0.9 else [1.0, 0.0, 0.0], along))
        other = cross(along, side)
        profile = [(-0.02, 0.6), (0.0, 1.0), (0.33, bulge), (0.9, 1.0), (1.0, 0.9)]
        rings = [[add(a, mul(sub(b, a), -0.05))]]
        for t, k in profile:
            r = (ra + (rb - ra) * max(t, 0.0)) * k
            c = add(a, mul(sub(b, a), t))
            rings.append([
                add(c, add(mul(side, math.cos(u) * r), mul(other, math.sin(u) * r)))
                for u in (math.tau * i / sides for i in range(sides))
            ])
        rings.append([add(a, mul(sub(b, a), 1.03))])
        self.rings(rings, bone)


def quat(axis, angle):
    s = math.sin(angle / 2)
    return [axis[0] * s, axis[1] * s, axis[2] * s, math.cos(angle / 2)]


def qmul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return [aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz]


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


def glb(rig, surfaces, animations):
    blob, views, accessors = bytearray(), [], []

    def accessor(values, kind, comp, target=None, bounds=False):
        width = {"SCALAR": 1, "VEC3": 3, "VEC4": 4, "MAT4": 16}[kind]
        flat = [x for v in values for x in v] if width > 1 else list(values)
        while len(blob) % 4:
            blob.append(0)
        start = len(blob)
        blob.extend(struct.pack(f"<{len(flat)}{ {5126: 'f', 5121: 'B'}[comp] }", *flat))
        views.append({"buffer": 0, "byteOffset": start, "byteLength": len(blob) - start,
                      **({"target": target} if target else {})})
        a = {"bufferView": len(views) - 1, "componentType": comp, "count": len(values), "type": kind}
        if bounds:
            cols = list(zip(*values)) if width > 1 else [values]
            a["min"], a["max"] = [min(c) for c in cols], [max(c) for c in cols]
        accessors.append(a)
        return len(accessors) - 1

    nodes = []
    for i, name in enumerate(rig.names):
        parent = rig.parents[i]
        at = rig.at[i] if parent is None else sub(rig.at[i], rig.at[parent])
        node = {"name": name, "translation": at}
        kids = [k for k, p in enumerate(rig.parents) if p == i]
        if kids:
            node["children"] = kids
        nodes.append(node)
    primitives, materials = [], []
    for s, material in surfaces:
        weights = [[1.0, 0.0, 0.0, 0.0]] * len(s.pos)
        primitives.append({
            "attributes": {
                "POSITION": accessor(s.pos, "VEC3", 5126, 34962, True),
                "NORMAL": accessor(s.nor, "VEC3", 5126, 34962),
                "JOINTS_0": accessor([[b, 0, 0, 0] for b in s.bone], "VEC4", 5121, 34962),
                "WEIGHTS_0": accessor(weights, "VEC4", 5126, 34962),
            },
            "material": len(materials),
        })
        materials.append(material)
    inverse = [[1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -p[0], -p[1], -p[2], 1] for p in rig.at]
    skin = {"joints": list(range(len(rig.names))), "skeleton": 0,
            "inverseBindMatrices": accessor(inverse, "MAT4", 5126)}
    nodes.append({"name": "spider", "mesh": 0, "skin": 0})
    anims = []
    for name, (times, tracks) in animations.items():
        t = accessor(times, "SCALAR", 5126, None, True)
        samplers, channels = [], []
        for (bone, path), values in tracks.items():
            kind = "VEC3" if path == "translation" else "VEC4"
            if path == "translation":  # relative to the parent
                values = [sub(v, rig.at[rig.parents[bone]]) for v in values]
            channels.append({"sampler": len(samplers), "target": {"node": bone, "path": path}})
            samplers.append({"input": t, "output": accessor(values, kind, 5126)})
        anims.append({"name": name, "samplers": samplers, "channels": channels})
    while len(blob) % 4:
        blob.append(0)
    doc = {
        "asset": {"version": "2.0", "generator": "tools/make_spider.py"},
        "scene": 0, "scenes": [{"nodes": [0, len(nodes) - 1]}], "nodes": nodes,
        "meshes": [{"name": "spider", "primitives": primitives}], "materials": materials,
        "skins": [skin], "animations": anims, "accessors": accessors, "bufferViews": views,
        "buffers": [{"byteLength": len(blob)}],
    }
    text = json.dumps(doc, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    total = 12 + 8 + len(text) + 8 + len(blob)
    return (struct.pack("<4sII", b"glTF", 2, total) + struct.pack("<I4s", len(text), b"JSON") + text
            + struct.pack("<I4s", len(blob), b"BIN\0") + bytes(blob))


if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(__file__))
    path = os.path.normpath(os.path.join(here, "..", "godot", "models", "proto_spider.glb"))
    rig, surfaces = build()
    data = glb(rig, surfaces, clips(rig))
    with open(path, "wb") as f:
        f.write(data)
    print(f"{path}: {len(rig.names)} bones, {sum(len(s.pos) // 3 for s, _ in surfaces)} triangles, {len(data)} bytes")
