"""Shapes with flat faces, and the paint on them: every face gets texels of its own, laid
along its grain and coloured from a short row of colours, shadows toward plum and lights
toward cream. That is how the supplied models are painted, too.
"""
import math

import numpy as np

import glb

# from dark to light; the first ones are the palette of the decisions document
ROWS = {
    "limb": "1C1421 241827 31222D 453035 5E4540",
    "wood": "3A1D25 54292A 69332B 813F2D 9A4E30 B35C32",
    "bark": "241827 31222D 453035 5C3B36 7A4C39 98613F",
    "pale": "9A6A4A B47D58 D5A475 EAC18C F9E0B4",
    "amber": "7A3320 A75F26 C87F2E E79F3C F7C668 FFE6A0",
    "red": "5C1830 8A1D2B A7262A CB3A2C EB5131 FF8450",
    "coral": "5E2B40 893949 B0464A D0584D F37D57 FFAE80",
    "leaf": "24443A 3E6B33 538635 6F9B3A 8BB03F B9C95A",
    "moss": "14292B 1F4034 2F5A35 437438 5F8E3C 8CAB48",
    "teal": "0B3642 04646D 089294 17B0A7 1EBFB0 7CE3C8",
    "silk": "5F7C8E 8AA3AE B4C4C4 DCDDCB F6EFD6",
    "frost": "2F6E80 408E99 5CACB2 83C5C7 A9DFDD D8F3E6",
    "stone": "1E2A42 2A3C53 3B536C 4A6783 6E8BA0 A3B9BE",
    "violet": "3E2654 65397D 874FA1 A664B6 C478CB E7A9DC",
    "cloth": "191437 282151 3F3477 4F448E 6A60A8",
    "lichen": "3F5E54 5F8168 83A47C A9C08F D0D7A6 EFECC4",
    "crust": "6B4A34 97713F BF9A4A DDC163 F3E493",
    "sap": "6B2A20 A04A22 CC7426 EC9F36 FCCB66 FFECAC",
    "chitin": "120E1C 1F1A33 2E2C4A 44506C 6A8290 A5BFBC",
    "mush": "6A3A30 96583C C08152 DFAE77 F5D7A4 FFF0CF",
    "dirt": "1E1420 32202A 4A2F2F 64423A 7F5A45",
    "timber": "180C10 311815 4E281A 743D20 A25C2A D08A40",
    "copper": "3E1410 762A1A A8431F D0622C F08E4C FFD09A",
    "brass": "2C1A0C 5E3A10 96641A CC952A F2C64E FFF6B8",
    "thread": "5A4028 93744C C9A873 EBD3A0 FFF0CC",
    "wing": "6A5A68 95808A C3AFA0 E8D8B0 FFF2CE",
}
ROWS = {k: np.array([[int(c[i:i + 2], 16) for i in (0, 2, 4)] for c in v.split()], float) for k, v in ROWS.items()}
# how strongly the grain, the patches and single texels show, and how long the grain is
FEEL = {
    "wood": (1.5, 0.7, 0.5, 9), "bark": (1.5, 0.9, 0.6, 7), "limb": (1.1, 0.8, 0.5, 6), "pale": (1.3, 0.5, 0.5, 10),
    "silk": (1.4, 0.4, 0.4, 9), "leaf": (0.7, 0.8, 0.5, 4), "moss": (0.8, 1.1, 0.8, 2), "lichen": (0.6, 0.9, 0.6, 2),
    "stone": (0.4, 1.2, 0.5, 2), "sap": (0.3, 1.1, 0.3, 2), "amber": (0.4, 1.1, 0.4, 2), "frost": (0.8, 0.7, 0.4, 5),
    "timber": (1.5, 0.7, 0.5, 9), "thread": (0.6, 0.3, 0.4, 6), "copper": (0.5, 1.1, 0.5, 2), "brass": (0.3, 0.8, 0.3, 2),
}


def vec(p):
    return np.asarray(p, float)


def unit(v):
    v = vec(v)
    return v / max(np.linalg.norm(v), 1e-12)


def _dice(i, j, k, seed):
    h = (i * 374761393 + j * 668265263 + k * 2147483647 + seed * 1274126177) & 0xFFFFFFFF
    h = ((h ^ (h >> 13)) * 1103515245) & 0xFFFFFFFF
    h = ((h ^ (h >> 16)) * 2654435761) & 0xFFFFFFFF
    return ((h ^ (h >> 15)) & 0xFFFF) / 65535.0


def cells(p, seed):
    """A number from -0.5 to 0.5 for the cell of a grid each point is in."""
    q = np.floor(p).astype(np.int64)
    return _dice(q[..., 0], q[..., 1], q[..., 2], seed) - 0.5


# How deep the paint makes a surface look: how much its grain stands out, and how strong the
# cracks along it are.
DEEP = {"wood": (1.0, 2.2), "bark": (1.1, 2.6), "limb": (0.9, 1.6), "pale": (0.8, 1.6), "moss": (1.3, 0), "lichen": (0.9, 0),
        "leaf": (0.8, 0), "stone": (1.1, 0), "silk": (0.8, 1.0), "chitin": (0.8, 0), "dirt": (1.2, 0)}
SUN = np.array([-0.38, 0.82, 0.42])


def _rays(n=26):
    """Directions all around, evenly."""
    k = np.arange(n) + 0.5
    y = 1 - 2 * k / n
    a = math.pi * (1 + 5 ** 0.5) * k
    r = np.sqrt(1 - y * y)
    return np.stack([r * np.cos(a), y, r * np.sin(a)], 1)


class Painter:
    def __init__(self, rate, seed=1, deep=0.0):
        """`rate` is texels per metre. With `deep` (m) shadows as far as that reach are
        painted in, and few, strong tones."""
        self.rate, self.seed, self.deep = rate, seed, deep
        self.rng = np.random.default_rng(seed)
        self.charts = []
        self.bone = 0
        # how far a point sways (m); darker below this height, by how much
        self.sway = lambda p: 0.0
        self.foot = None

    def rand(self, lo=0.0, hi=1.0):
        return float(self.rng.uniform(lo, hi))

    # shapes ------------------------------------------------------------------------

    def face(self, mat, points, grain=(0, 1, 0), tone=0.5, glow=None, marks=None, cut=None):
        """A face with its corners against the clock. `glow` is a colour like FFC674;
        `marks(points)` adds to the tone of texels, `cut` see `card`."""
        self.charts.append(dict(mat=mat, points=[vec(p) for p in points], grain=vec(grain), tone=tone, glow=glow,
                                bone=self.bone, sway=[self.sway(vec(p)) for p in points], marks=marks, cut=cut,
                                foot=self.foot))

    def card(self, mat, a, b, up, shape, part=(0.0, 1.0), tone=0.5, both=True, top=None, marks=None):
        """A flat piece from `a` to `b` along its foot, and as high as `up`, cut out in
        texels: `shape(x, y, wide, high)` says where it is, with x and y from 0 to 1 and its
        size in texels. `part` is which part of the height of the shape this one is, `top`
        the vector along its upper edge, if that is another one."""
        a, b, up = vec(a), vec(b), vec(up)
        side = b - a
        mid = (a + b) / 2 + up
        top = side if top is None else vec(top)
        ring = [a, b, mid + top / 2, mid - top / 2]
        cut = (a, side, up, shape, part)
        self.face(mat, ring, grain=up, tone=tone, cut=cut, marks=marks)
        if both:
            self.face(mat, ring[::-1], grain=up, tone=tone - 0.14, cut=cut, marks=marks)

    def strip(self, mat, points, sides, shape, **how):
        """Cards one after another along a line, across it `sides`, as one shape."""
        points = [vec(p) for p in points]
        long = [0.0]
        for p, q in zip(points, points[1:]):
            long.append(long[-1] + np.linalg.norm(q - p))
        for i in range(len(points) - 1):
            w0, w1 = vec(sides[i]), vec(sides[i + 1])
            self.card(mat, points[i] - w0 / 2, points[i] + w0 / 2, points[i + 1] - points[i], shape, top=w1,
                      part=(long[i] / long[-1], long[i + 1] / long[-1]), **how)

    def flat(self, mat, ring, both=False, **how):
        self.face(mat, ring, **how)
        if both:
            self.face(mat, ring[::-1], **how)

    def skin(self, mat, rings, close=True, caps=(True, True), **how):
        """Between closed rings of as many points each; single points are tips."""
        how.setdefault("grain", vec(np.mean(rings[-1], 0)) - vec(np.mean(rings[0], 0)))
        for lo, hi in zip(rings, rings[1:]):
            n = max(len(lo), len(hi))
            for i in range(n if close else n - 1):
                a, b = lo[i % len(lo)], lo[(i + 1) % len(lo)]
                c, d = hi[(i + 1) % len(hi)], hi[i % len(hi)]
                if len(lo) == 1:
                    self.face(mat, [a, c, d], **how)
                elif len(hi) == 1:
                    self.face(mat, [a, b, c], **how)
                else:
                    self.face(mat, [a, b, c, d], **how)
        end = dict(how, grain=vec(rings[0][0]) - vec(rings[0][len(rings[0]) // 2]))
        if caps[0] and len(rings[0]) > 2:
            self.face(mat, rings[0][::-1], **end)
        if caps[1] and len(rings[-1]) > 2:
            self.face(mat, rings[-1], **end)

    def ring_loft(self, mat, rows, sides=8, turn=0.0, rough=0.0, **how):
        """Rings around the y axis from (middle, radius x, radius z), from below to above."""
        rings = []
        for at, rx, rz in rows:
            ring = []
            for i in range(sides):
                a = turn + math.tau * i / sides
                k = 1 + (self.rand(-rough, rough) if rough else 0)
                ring.append(vec(at) + [rx * k * math.sin(a), 0, rz * k * math.cos(a)])
            rings.append(ring)
        self.skin(mat, rings, **how)

    def tube(self, mat, points, radii, sides=6, flat=1.0, tip=False, rough=0.0, **how):
        """Along a line of points; `flat` squeezes it, `tip` ends it in a point."""
        points = [vec(p) for p in points]
        rings, ref = [], None
        last = len(points) - 1
        ring = last > 2 and np.allclose(points[0], points[-1])
        for i, p in enumerate(points):
            d = unit(points[min(i + 1, last)] - points[max(i - 1, 0)])
            if ring and i in (0, last):
                d = unit(points[1] - points[-2])
            if ref is None:
                ref = vec([0, 1, 0]) if abs(d[1]) < 0.9 else vec([1, 0, 0])
            u = unit(np.cross(ref, d))
            ref = np.cross(d, u)
            if tip and i == len(points) - 1:
                rings.append([p])
                continue
            r = radii[i]
            rings.append([p + r * (1 + (self.rand(-rough, rough) if rough else 0))
                          * (u * math.cos(a) + ref * flat * math.sin(a))
                          for a in (math.tau * (k + 0.5) / sides for k in range(sides))])
        self.skin(mat, rings, **how)

    def limb(self, mat, a, b, ra, rb, sides=6, **how):
        self.tube(mat, [a, b], [ra, rb], sides, **how)

    def blob(self, mat, at, size, sides=7, stacks=4, rough=0.08, turn=None, **how):
        """A ball of flat faces, a little uneven."""
        turn = self.rand(0, 6) if turn is None else turn
        rings = []
        for k in range(stacks + 1):
            t = math.pi * k / stacks
            if k in (0, stacks):
                rings.append([vec(at) + [0, -math.cos(t) * size[1], 0]])
                continue
            rings.append([vec(at) + [math.sin(t) * math.sin(a) * size[0] * q, -math.cos(t) * size[1] * (2 - q),
                                     math.sin(t) * math.cos(a) * size[2] * q]
                          for a, q in ((turn + math.tau * i / sides, 1 + self.rand(-rough, rough))
                                       for i in range(sides))])
        how.setdefault("grain", (0, 1, 0))
        self.skin(mat, rings, **how)

    def leaf(self, mat, a, b, wide, up=(0, 1, 0), fold=0.25, bow=0.12, parts=3, vein=True, tone=0.5, under=None):
        """A leaf from a to b with a fold down its middle, `up` on its upper side. Two
        faces across, with both sides."""
        a, b, up = vec(a), vec(b), unit(up)
        d = b - a
        long = np.linalg.norm(d)
        side = unit(np.cross(d, up))
        up = unit(np.cross(side, d))
        shape = [math.sin(math.pi * min(1.0, (k / parts) ** 0.8)) ** 0.8 for k in range(parts + 1)]
        mid = [a + d * k / parts + up * bow * long * math.sin(math.pi * k / parts) for k in range(parts + 1)]
        for s in (-1, 1):
            edge = [m + side * s * wide * w + up * fold * wide * w for m, w in zip(mid, shape)]

            def marks(p, s=s):
                off = np.abs((p - a) @ side)
                return np.where(off < 0.8 / self.rate, 1.6, 0.0) if vein else 0.0

            for k in range(parts):
                ring = [mid[k], edge[k], edge[k + 1], mid[k + 1]]
                if parts == 1:  # one corner on each side
                    m = a + d * 0.45 + up * (bow * long + fold * wide)
                    ring = [a, m + side * s * wide, b]
                elif k == 0:
                    ring = [mid[0], edge[1], mid[1]]
                elif k == parts - 1:
                    ring = [mid[k], edge[k], mid[k + 1]]
                if s < 0:
                    ring = ring[::-1]
                self.face(mat, ring, grain=d, tone=tone, marks=marks)
                self.face(under or mat, ring[::-1], grain=d, tone=tone - 0.2)

    def chunk(self, mat, ring, high, inset=0.8, tilt=(0, 0), top=None, side_tone=0.4, tone=0.6, **how):
        """A thick slab: its outline on the ground (against the clock from above), its
        height, and its top a little smaller."""
        ring = [vec(p) for p in ring]
        mid = np.mean(ring, 0)
        upper = [mid + (p - mid) * inset + [0, high + tilt[0] * (p - mid)[0] + tilt[1] * (p - mid)[2], 0] for p in ring]
        n = len(ring)
        for i in range(n):
            self.face(mat, [ring[i], ring[(i + 1) % n], upper[(i + 1) % n], upper[i]], tone=side_tone, **how)
        self.face(top or mat, upper, tone=tone, **{**how, "grain": how.get("grain", (0, 0, 1))})

    def outline(self, wide, long, sides=7, rough=0.18, at=(0, 0, 0)):
        """An uneven outline on the ground, against the clock seen from above."""
        turn = self.rand(0, 1)
        return [vec(at) + [wide * k * math.sin(a), 0, long * k * math.cos(a)]
                for a, k in ((turn + math.tau * i / sides, 1 + self.rand(-rough, rough)) for i in range(sides))]

    # paint -------------------------------------------------------------------------

    def _paint(self, c):
        """The texels of one chart: (image, texel of each corner)."""
        pts = np.array(c["points"])
        n = np.zeros(3)
        for i in range(1, len(pts) - 1):
            n += np.cross(pts[i] - pts[0], pts[i + 1] - pts[0])
        n = unit(n)
        v = c["grain"] - n * (c["grain"] @ n)
        if np.linalg.norm(v) < 1e-3 * max(np.linalg.norm(c["grain"]), 1e-9):
            v = pts[1] - pts[0]
        v = unit(v)
        u = np.cross(v, n)
        flat = np.stack([pts @ u, pts @ v], 1) * self.rate
        lo = np.floor(flat.min(0))
        size = np.maximum(np.ceil(flat.max(0)) - lo, 1).astype(int) + 2
        corner = flat - lo + 1
        gx, gy = np.meshgrid(np.arange(size[0]) + 0.5, np.arange(size[1]) + 0.5)
        s, t = (gx - 1 + lo[0]) / self.rate, (gy - 1 + lo[1]) / self.rate
        p = s[..., None] * u + t[..., None] * v + n * (pts.mean(0) @ n)
        if self.deep:
            return self._paint_deep(c, pts, n, u, v, s, t, p, gx, gy, corner)
        row = ROWS[c["mat"]]
        grain, patch, fine, long = FEEL.get(c["mat"], (0.8, 0.8, 0.5, 4))
        r = self.rate
        # along the grain, across it, and which way the face looks
        q = np.stack([t * r / long + 3.7 * cells(np.stack([s * r, 0 * s, 0 * s], -1), self.seed + 3), s * r,
                      np.full_like(s, round(float(n @ [3.1, 5.7, 9.3]), 1) * 10)], -1)
        level = c["tone"] * (len(row) - 1)
        level = level + 0.75 * n[1] - 0.12 * n[0]
        level = level + grain * cells(q, self.seed)
        level = level + patch * (cells(p * r / 5 + 100, self.seed + 1) + cells(p * r / 2.5 + 50, self.seed + 2)) * 0.7
        level = level + fine * cells(np.stack([gx, gy, 0 * gx + q[0, 0, 2]], -1), self.seed + 4)
        if c["marks"] is not None:
            level = level + c["marks"](p)
        if c["foot"]:
            y0, y1, much = c["foot"]
            level = level - much * np.clip((y1 - p[..., 1]) / (y1 - y0), 0, 1)
        # the upper edges of a face catch the light, the lower ones lie in shade
        k = len(pts)
        for i in range(k):
            a, b = corner[i], corner[(i + 1) % k]
            e = b - a
            size_e = np.hypot(*e)
            if size_e < 1.5:
                continue
            off = np.abs((gx - a[0]) * e[1] - (gy - a[1]) * e[0]) / size_e
            high = (pts[i] + pts[(i + 1) % k])[1] / 2 - pts[:, 1].mean()
            tall = max(np.ptp(pts[:, 1]), 0.25 / 1)
            level = level + np.where(off < 0.75, np.clip(1.6 * high / tall, -0.5, 0.8) + 0.12, 0)
        level = np.clip(np.round(level * 2) / 2, 0, len(row) - 1)
        i = np.minimum(level.astype(int), len(row) - 2)
        f = (level - i)[..., None]
        return np.round(row[i] * (1 - f) + row[i + 1] * f).astype(np.uint8), corner

    def _paint_deep(self, c, pts, n, u, v, s, t, p, gx, gy, corner):
        """The same, but as if the surface were not flat: with shadows where others are near,
        cracks with a lit edge, and few tones."""
        row = ROWS[c["mat"]]
        steps = len(row) - 1
        grain, patch, fine, long = FEEL.get(c["mat"], (0.8, 0.8, 0.5, 4))
        relief, cracks = DEEP.get(c["mat"], (0.7, 0))
        r = self.rate
        level = c["tone"] * steps + 1.5 * (n @ SUN) - 0.35
        # how high the surface is: its light side is toward the sun
        look = round(float(n @ [3.1, 5.7, 9.3]), 1) * 10

        def high(ds, dt):
            a, b = s * r + ds, t * r + dt
            shift = 3.7 * cells(np.stack([a, 0 * a, 0 * a], -1), self.seed + 3)
            along = cells(np.stack([b / long + shift, a, np.full_like(a, look)], -1), self.seed)
            q = p + (u * ds + v * dt) / r
            broad = cells(q * r / 4 + 100, self.seed + 1) + cells(q * r / 2 + 50, self.seed + 2)
            return grain * along + 0.7 * patch * broad

        here = high(0, 0)
        level = level + 0.7 * here + relief * (here - 0.5 * high(-1, 0) - 0.5 * high(0, 1))
        if cracks:
            def crack(ds):
                a = s * r + ds
                b = t * r / (1.6 * long) + 2.9 * cells(np.stack([a, 0 * a, 0 * a], -1), self.seed + 5)
                return cells(np.stack([b, a, np.full_like(a, look)], -1), self.seed + 6) > 0.27
            level = level - cracks * crack(0) + 0.45 * cracks * (crack(1) & ~crack(0))
        level = level + 0.6 * fine * cells(np.stack([gx, gy, 0 * gx + look], -1), self.seed + 4)
        if c["marks"] is not None:
            level = level + c["marks"](p)
        if c["foot"]:
            y0, y1, much = c["foot"]
            level = level - 0.6 * much * np.clip((y1 - p[..., 1]) / (y1 - y0), 0, 1)
        on = np.ones(s.shape, bool)
        if c["cut"]:
            a, side, up, shape, part = c["cut"]
            wide, tall = np.linalg.norm(side) * r, np.linalg.norm(up) * r / max(part[1] - part[0], 1e-6)

            def there(ds, dt):
                q = p + (u * ds + v * dt) / r - a
                # by the two edges, which need not be at right angles
                m = np.array([[side @ side, side @ up], [side @ up, up @ up]])
                x, y = np.moveaxis(np.stack([q @ side, q @ up], -1) @ np.linalg.inv(m), -1, 0)
                y = part[0] + y * (part[1] - part[0])
                return shape(x, y, wide, tall), y
            on, y = there(0, 0)
            sign = 1 if v @ up > 0 else -1
            # tips catch the light, and the foot lies in shade
            level = level + 2.4 * (y - 0.45) + 1.3 * (on & ~there(0, sign)[0]) - 0.7 * (on & ~there(0, -sign)[0])
        else:
            k = len(pts)
            for i in range(k):
                a, b = corner[i], corner[(i + 1) % k]
                e = b - a
                size_e = np.hypot(*e)
                if size_e < 1.5:
                    continue
                off = np.abs((gx - a[0]) * e[1] - (gy - a[1]) * e[0]) / size_e
                up = (pts[i] + pts[(i + 1) % k])[1] / 2 - pts[:, 1].mean()
                level = level + np.where(off < 0.8, np.clip(2.2 * up / max(np.ptp(pts[:, 1]), 0.25), -0.9, 1.2), 0)
        level = level - 0.72 * steps * self._shade(p, n)
        level = np.clip(np.round(level), 0, steps).astype(int)
        return np.concatenate([row[level], np.where(on, 255.0, 0.0)[..., None]], -1).astype(np.uint8), corner

    def _shade(self, p, n):
        """How much of the sky is hidden from these points by the rest of the model and the
        ground: 0 to 1."""
        d = _rays()
        w = np.maximum(d @ n, 0)
        d, w = d[w > 0.08], w[w > 0.08]
        at = p.reshape(-1, 3) + n * 0.02 * self.deep
        hidden = np.zeros((len(at), len(d)))
        # the ground
        down = np.where(d[:, 1] < -1e-3, -d[:, 1], 1e-3)
        reach = np.maximum(at[:, 1:2], 0) / down[None]
        hidden = np.where((d[:, 1] < -1e-3)[None], np.clip(1 - reach / self.deep, 0, 1) * 0.8, 0)
        a, e1, e2, much = self._tris
        near = np.linalg.norm(a - at.mean(0), axis=1) < self.deep + np.ptp(at, 0).max() + 1.2
        a, e1, e2, much = a[near], e1[near], e2[near], much[near]
        for j, ray in enumerate(d):
            h = np.cross(ray, e2)
            det = (e1 * h).sum(1)
            ok = np.abs(det) > 1e-9
            f = np.where(ok, 1 / np.where(ok, det, 1), 0)
            q = at[:, None] - a[None]
            x = (q * h[None]).sum(-1) * f
            c = np.cross(q, e1[None])
            y = (c @ ray) * f
            z = (c * e2[None]).sum(-1) * f
            hit = ok & (x >= 0) & (y >= 0) & (x + y <= 1) & (z > 0.015 * self.deep) & (z < self.deep)
            hidden[:, j] = np.maximum(hidden[:, j], (hit * (1 - z / self.deep) * much).max(1, initial=0))
        return ((hidden * w).sum(1) / w.sum()).reshape(p.shape[:-1])

    def mesh(self):
        """All of it on one texture."""
        if self.deep:
            tris, much = [], []
            for c in self.charts:
                pts = c["points"]
                for j in range(1, len(pts) - 1):
                    tris.append((pts[0], pts[j] - pts[0], pts[j + 1] - pts[0]))
                    much.append(0.5 if c["cut"] else 1.0)
            self._tris = (*np.moveaxis(np.array(tris), 1, 0), np.array(much))
        done, glows, deep = [], {}, 4 if self.deep else 3
        for c in self.charts:
            if c["glow"]:
                rgb = [int(c["glow"][i:i + 2], 16) for i in (0, 2, 4)]
                if c["glow"] not in glows:
                    glows[c["glow"]] = [np.full((4, 4, deep), (rgb + [255])[:deep], np.uint8), None]
                done.append((None, None))
            else:
                done.append(self._paint(c))
        boxes = [[im.shape[1], im.shape[0], im, i] for i, (im, _) in enumerate(done) if im is not None]
        boxes += [[4, 4, g[0], name] for name, g in glows.items()]
        boxes.sort(key=lambda b: (-b[1], -b[0]))
        area = sum(b[0] * b[1] for b in boxes)
        w = 16
        while w < max(b[0] for b in boxes) or w * w * 2 < area:
            w *= 2
        spots, x, y, shelf = {}, 0, 0, 0
        for bw, bh, im, key in boxes:
            if x + bw > w:
                x, y, shelf = 0, y + shelf, 0
            spots[key] = (x, y)
            x, shelf = x + bw, max(shelf, bh)
        h = 16
        while h < y + shelf:
            h *= 2
        image = np.zeros((h, w, deep), np.uint8)
        for bw, bh, im, key in boxes:
            x, y = spots[key]
            image[y:y + bh, x:x + bw] = im
        pos, uv, lit, bones, sway = [], [], [], [], []
        for i, c in enumerate(self.charts):
            pts = c["points"]
            for j in range(1, len(pts) - 1):
                three = (0, j, j + 1)
                pos.append([pts[k] for k in three])
                if c["glow"]:
                    x, y = spots[c["glow"]]
                    uv.append([[x + 2, y + 2]] * 3)
                else:
                    x, y = spots[i]
                    uv.append([done[i][1][k] + [x, y] for k in three])
                lit.append(bool(c["glow"]))
                bones.append(c["bone"])
                sway.append([c["sway"][k] for k in three])
        return glb.Mesh(pos, uv, image, lit, bones, sway)
