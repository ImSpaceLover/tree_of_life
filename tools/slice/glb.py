"""Writes models as .glb files: one mesh, one small painted texture, one material.

A vertex colour holds what the shader needs besides the texture (hyper_model.gdshader):
rgb is the mean colour of its face, for far away, and alpha 0 means that it glows. The
second UV holds how far a point sways in the wind (metres).
"""
import json
import os
import struct
import sys
import zlib

import numpy as np

HERE = os.path.dirname(os.path.abspath(__file__))
GODOT = os.path.normpath(os.path.join(HERE, "..", "..", "godot"))
sys.path.insert(0, os.path.dirname(HERE))


def png(rgb):
    """An image (h, w, 3 or 4) of bytes as a PNG file."""
    h, w, deep = rgb.shape
    raw = b"".join(b"\0" + rgb[y].tobytes() for y in range(h))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    head = struct.pack(">IIBBBBB", w, h, 8, 2 if deep == 3 else 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b"")


def linear(c):
    c = np.asarray(c, float) / 255.0
    return np.where(c <= 0.04045, c / 12.92, ((c + 0.055) / 1.055) ** 2.4)


class Mesh:
    """Triangles: positions (n, 3, 3), texels (n, 3, 2) of `image`, and for each triangle
    whether it glows and its bone; for each corner how far it sways."""

    def __init__(self, pos, uv, image, glows=None, bones=None, sway=None):
        n = len(pos)
        self.pos = np.asarray(pos, float)
        self.uv = np.asarray(uv, float)
        self.image = np.asarray(image, np.uint8)
        self.glows = np.zeros(n, bool) if glows is None else np.asarray(glows, bool)
        self.bones = np.zeros(n, int) if bones is None else np.asarray(bones, int)
        self.sway = np.zeros((n, 3)) if sway is None else np.asarray(sway, float)

    def means(self):
        """The mean colour of each face (linear)."""
        h, w, _ = self.image.shape
        out = np.zeros((len(self.pos), 3))
        lin = linear(self.image[..., :3])
        # what is cut out doesn't count
        on = self.image[..., 3:] / 255.0 if self.image.shape[2] == 4 else np.ones((h, w, 1))
        many = np.full((len(self.pos), 1), 1e-6)
        weights = [(a / 6 + 1 / 12, b / 6 + 1 / 12) for a in range(6) for b in range(6 - a)]
        for a, b in weights:
            p = self.uv[:, 0] * (1 - a - b) + self.uv[:, 1] * a + self.uv[:, 2] * b
            x = np.clip(p[:, 0].astype(int), 0, w - 1)
            y = np.clip(p[:, 1].astype(int), 0, h - 1)
            out += lin[y, x] * on[y, x]
            many += on[y, x]
        return out / many

    def normals(self):
        n = np.cross(self.pos[:, 1] - self.pos[:, 0], self.pos[:, 2] - self.pos[:, 0])
        size = np.linalg.norm(n, axis=1, keepdims=True)
        return n / np.maximum(size, 1e-12)

    def whole(self):
        """Without triangles that have no area."""
        n = np.cross(self.pos[:, 1] - self.pos[:, 0], self.pos[:, 2] - self.pos[:, 0])
        keep = np.linalg.norm(n, axis=1) > 1e-9
        return Mesh(self.pos[keep], self.uv[keep], self.image, self.glows[keep], self.bones[keep], self.sway[keep])


def write(path, mesh, rig=None, animations=None):
    """`rig` is a `creature_model.Rig`, `animations` as in `creature_model.glb`."""
    from creature_model import sub

    name = os.path.splitext(os.path.basename(path))[0]
    mesh = mesh.whole()
    blob, views, accessors = bytearray(), [], []

    def view(data):
        while len(blob) % 4:
            blob.append(0)
        views.append({"buffer": 0, "byteOffset": len(blob), "byteLength": len(data)})
        blob.extend(data)
        return len(views) - 1

    def accessor(values, kind, comp=5126, normal=False, bounds=False):
        values = np.asarray(values)
        a = {"bufferView": view(values.astype({5126: "<f4", 5121: "u1"}[comp]).tobytes()),
             "componentType": comp, "count": len(values), "type": kind}
        if normal:
            a["normalized"] = True
        if bounds:
            f = values.astype("<f4").reshape(len(values), -1)
            a["min"], a["max"] = [float(x) for x in f.min(0)], [float(x) for x in f.max(0)]
        accessors.append(a)
        return len(accessors) - 1

    h, w, _ = mesh.image.shape
    rgb = np.repeat(mesh.means(), 3, axis=0)
    alpha = np.repeat(np.where(mesh.glows, 0.0, 1.0), 3)[:, None]
    attributes = {
        "POSITION": accessor(mesh.pos.reshape(-1, 3), "VEC3", bounds=True),
        "NORMAL": accessor(np.repeat(mesh.normals(), 3, axis=0), "VEC3"),
        "TEXCOORD_0": accessor(mesh.uv.reshape(-1, 2) / [w, h], "VEC2"),
        "COLOR_0": accessor(np.hstack([rgb, alpha]), "VEC4"),
    }
    if mesh.sway.any():
        s = mesh.sway.reshape(-1, 1)
        attributes["TEXCOORD_1"] = accessor(np.hstack([s, np.zeros_like(s)]), "VEC2")
    doc = {
        "asset": {"version": "2.0", "generator": "Tree of Life tools/slice"}, "scene": 0,
        "materials": [{"name": "painted", "pbrMetallicRoughness": {
            "baseColorTexture": {"index": 0}, "metallicFactor": 0, "roughnessFactor": 1}}],
        "textures": [{"sampler": 0, "source": 0}],
        "samplers": [{"magFilter": 9728, "minFilter": 9728, "wrapS": 33071, "wrapT": 33071}],
        "images": [{"name": name, "mimeType": "image/png", "bufferView": view(png(mesh.image))}],
    }
    if rig is None:
        doc["nodes"] = [{"name": name, "mesh": 0}]
        doc["scenes"] = [{"nodes": [0]}]
    else:
        joints = np.zeros((len(mesh.pos) * 3, 4), int)
        joints[:, 0] = np.repeat(mesh.bones, 3)
        attributes["JOINTS_0"] = accessor(joints, "VEC4", 5121)
        attributes["WEIGHTS_0"] = accessor(np.tile([1.0, 0, 0, 0], (len(joints), 1)), "VEC4")
        nodes = []
        for i, bone in enumerate(rig.names):
            parent = rig.parents[i]
            at = rig.at[i] if parent is None else sub(rig.at[i], rig.at[parent])
            node = {"name": bone, "translation": [float(x) for x in at]}
            kids = [k for k, p in enumerate(rig.parents) if p == i]
            if kids:
                node["children"] = kids
            nodes.append(node)
        inverse = [[1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, -p[0], -p[1], -p[2], 1] for p in rig.at]
        doc["skins"] = [{"joints": list(range(len(rig.names))), "skeleton": 0,
                         "inverseBindMatrices": accessor(inverse, "MAT4")}]
        nodes.append({"name": name, "mesh": 0, "skin": 0})
        doc["nodes"] = nodes
        doc["scenes"] = [{"nodes": [0, len(nodes) - 1]}]
        doc["animations"] = []
        for clip, (times, tracks) in (animations or {}).items():
            t = accessor(np.asarray(times)[:, None], "SCALAR", bounds=True)
            samplers, channels = [], []
            for (bone, what), values in tracks.items():
                if what == "translation":  # relative to the parent
                    values = [sub(v, rig.at[rig.parents[bone]]) for v in values]
                channels.append({"sampler": len(samplers), "target": {"node": bone, "path": what}})
                samplers.append({"input": t, "output": accessor(
                    values, "VEC3" if what in ("translation", "scale") else "VEC4")})
            doc["animations"].append({"name": clip, "samplers": samplers, "channels": channels})
    doc["meshes"] = [{"name": name, "primitives": [{"attributes": attributes, "material": 0}]}]
    doc["accessors"], doc["bufferViews"] = accessors, views
    while len(blob) % 4:
        blob.append(0)
    doc["buffers"] = [{"byteLength": len(blob)}]
    text = json.dumps(doc, separators=(",", ":")).encode()
    text += b" " * (-len(text) % 4)
    path = os.path.join(GODOT, path)
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(struct.pack("<4sII", b"glTF", 2, 28 + len(text) + len(blob)))
        f.write(struct.pack("<I4s", len(text), b"JSON") + text)
        f.write(struct.pack("<I4s", len(blob), b"BIN\0") + bytes(blob))
    lo, hi = mesh.pos.reshape(-1, 3).min(0), mesh.pos.reshape(-1, 3).max(0)
    size = " x ".join(f"{x:.2f}" for x in hi - lo)
    print(f"{name:16} {len(mesh.pos):5} triangles  {w}x{h}  {size} m")
    return mesh


def read(path):
    """A model that `write` made, without its bones."""
    import io

    from PIL import Image

    data = open(path, "rb").read()
    n = struct.unpack("<I", data[12:16])[0]
    doc, blob = json.loads(data[20:20 + n]), data[28 + n:]

    def part(i):
        v = doc["bufferViews"][i]
        return blob[v["byteOffset"]:v["byteOffset"] + v["byteLength"]]

    def values(i, wide):
        a = doc["accessors"][i]
        return np.frombuffer(part(a["bufferView"]), "<f4").reshape(-1, 3, wide)

    image = np.array(Image.open(io.BytesIO(part(doc["images"][0]["bufferView"]))).convert("RGBA"))
    h, w, _ = image.shape
    at = doc["meshes"][0]["primitives"][0]["attributes"]
    glows = values(at["COLOR_0"], 4)[:, 0, 3] < 0.25
    return Mesh(values(at["POSITION"], 3), values(at["TEXCOORD_0"], 2) * [w, h], image, glows)


def picture(mesh, size=256, yaw=0.6, pitch=0.35, back=(38, 52, 60), light=(0.35, 0.8, 0.5), span=None, roll=0.0):
    """A quick look at it, without the game."""
    pos = mesh.pos.reshape(-1, 3)
    cy, sy, cp, sp = np.cos(yaw), np.sin(yaw), np.cos(pitch), np.sin(pitch)
    turn = np.array([[cy, 0, -sy], [-sy * sp, cp, -cy * sp], [sy * cp, sp, cy * cp]])
    cr, sr = np.cos(roll), np.sin(roll)
    p = pos @ (np.array([[cr, -sr, 0], [sr, cr, 0], [0, 0, 1]]) @ turn).T
    lo, hi = p.min(0), p.max(0)
    k = size * 0.88 / (span or max(hi[0] - lo[0], hi[1] - lo[1]))
    mid = (lo + hi) / 2
    x = (p[:, 0] - mid[0]) * k + size / 2
    y = size / 2 - (p[:, 1] - mid[1]) * k
    q = np.stack([x, y, p[:, 2]], 1).reshape(-1, 3, 3)
    img = np.tile(np.array(back, float), (size, size, 1))
    depth = np.full((size, size), -1e9)
    lit = 0.62 + 0.45 * np.clip(mesh.normals() @ (np.array(light) / np.linalg.norm(light)), -0.4, 1)
    th, tw, _ = mesh.image.shape
    for t in range(len(q)):
        a, b, c = q[t]
        area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        if area >= -1e-9:  # seen from behind (y points down here)
            continue
        x0, x1 = max(int(min(a[0], b[0], c[0])), 0), min(int(max(a[0], b[0], c[0])) + 1, size - 1)
        y0, y1 = max(int(min(a[1], b[1], c[1])), 0), min(int(max(a[1], b[1], c[1])) + 1, size - 1)
        if x1 < x0 or y1 < y0:
            continue
        gx, gy = np.meshgrid(np.arange(x0, x1 + 1) + 0.5, np.arange(y0, y1 + 1) + 0.5)
        v = ((gx - a[0]) * (c[1] - a[1]) - (gy - a[1]) * (c[0] - a[0])) / area
        w = ((b[0] - a[0]) * (gy - a[1]) - (b[1] - a[1]) * (gx - a[0])) / area
        u = 1 - v - w
        z = u * a[2] + v * b[2] + w * c[2]
        part = depth[y0:y1 + 1, x0:x1 + 1]
        on = (u >= 0) & (v >= 0) & (w >= 0) & (z > part)
        if not on.any():
            continue
        uv = u[..., None] * mesh.uv[t, 0] + v[..., None] * mesh.uv[t, 1] + w[..., None] * mesh.uv[t, 2]
        tx = np.clip(uv[..., 0].astype(int), 0, tw - 1)
        ty = np.clip(uv[..., 1].astype(int), 0, th - 1)
        texel = mesh.image[ty, tx]
        on &= texel[..., 3] > 127 if texel.shape[-1] == 4 else True
        col = texel[..., :3].astype(float) * (1.0 if mesh.glows[t] else lit[t])
        img[y0:y1 + 1, x0:x1 + 1][on] = col[on]
        part[on] = z[on]
    return np.clip(img, 0, 255).astype(np.uint8)


def sheet(path, meshes, columns=6, size=256, **how):
    """A contact sheet of pictures; needs Pillow."""
    from PIL import Image, ImageDraw
    rows = -(-len(meshes) // columns)
    out = Image.new("RGB", (columns * size, rows * size), (38, 52, 60))
    draw = ImageDraw.Draw(out)
    for i, (name, mesh) in enumerate(meshes):
        at = (i % columns * size, i // columns * size)
        out.paste(Image.fromarray(picture(mesh, size, **how)), at)
        draw.text((at[0] + 6, at[1] + 4), name, fill=(255, 255, 255))
    out.save(path)
