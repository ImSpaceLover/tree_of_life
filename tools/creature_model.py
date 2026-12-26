"""What the scripts that make creature models share: bones, triangles that follow them, and
the .glb file. Only needs Python.

Metres, y up, facing -z, feet on y = 0. All bones have unrotated rest poses. The game looks
for these (godot/creatures/rig.gd):

    femur_N > tibia_N > foot_N    legs, in the order of the gait in crates/h3-sim
    segment_N                     the parts of a long body behind the first, under root
    elytron_l/r, wing_l/r         opened and beaten in flight

and for the clips `idle` and `walk`.
"""
import json
import math
import os
import struct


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


def knee_of(hip, foot, femur, tibia):
    """Where a leg of these two lengths bends, upwards, between hip and foot."""
    way = sub(foot, hip)
    far = math.sqrt(sum(x * x for x in way))
    along = (far * far + femur * femur - tibia * tibia) / (2 * far)
    way = mul(way, 1 / far)
    up = unit(sub([0.0, 1.0, 0.0], mul(way, way[1])))
    return add(add(hip, mul(way, along)), mul(up, math.sqrt(femur * femur - along * along)))


def glb(name, rig, surfaces, animations):
    """The model `name` as the bytes of a .glb file."""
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
    for i, bone_name in enumerate(rig.names):
        parent = rig.parents[i]
        at = rig.at[i] if parent is None else sub(rig.at[i], rig.at[parent])
        node = {"name": bone_name, "translation": at}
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
    nodes.append({"name": name, "mesh": 0, "skin": 0})
    anims = []
    for clip, (times, tracks) in animations.items():
        t = accessor(times, "SCALAR", 5126, None, True)
        samplers, channels = [], []
        for (bone, path), values in tracks.items():
            kind = "VEC3" if path == "translation" else "VEC4"
            if path == "translation":  # relative to the parent
                values = [sub(v, rig.at[rig.parents[bone]]) for v in values]
            channels.append({"sampler": len(samplers), "target": {"node": bone, "path": path}})
            samplers.append({"input": t, "output": accessor(values, kind, 5126)})
        anims.append({"name": clip, "samplers": samplers, "channels": channels})
    while len(blob) % 4:
        blob.append(0)
    doc = {
        "asset": {"version": "2.0", "generator": f"tools/make_{name}.py"},
        "scene": 0, "scenes": [{"nodes": [0, len(nodes) - 1]}], "nodes": nodes,
        "meshes": [{"name": name, "primitives": primitives}], "materials": materials,
        "skins": [skin], "animations": anims, "accessors": accessors, "bufferViews": views,
        "buffers": [{"byteLength": len(blob)}],
    }
    text = json.dumps(doc, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    total = 12 + 8 + len(text) + 8 + len(blob)
    return (struct.pack("<4sII", b"glTF", 2, total) + struct.pack("<I4s", len(text), b"JSON") + text
            + struct.pack("<I4s", len(blob), b"BIN\0") + bytes(blob))


def write(name, rig, surfaces, animations):
    here = os.path.dirname(os.path.abspath(__file__))
    path = os.path.normpath(os.path.join(here, "..", "godot", "models", f"proto_{name}.glb"))
    data = glb(name, rig, surfaces, animations)
    with open(path, "wb") as f:
        f.write(data)
    triangles = sum(len(s.pos) // 3 for s, _ in surfaces)
    print(f"{path}: {len(rig.names)} bones, {triangles} triangles, {len(data)} bytes")
