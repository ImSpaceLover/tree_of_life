// Shared by every shader that draws in H³: the camera, the lights, the haze, and how a
// surface point is lit. Points are hyperboloid vectors in camera space.
// `hyp_view_m` takes the render cell's chart to the camera. The Klein model is the
// perspective divide by W, so geodesic triangles rasterize normally: clip position =
// projection * (xyz * klein_scale, w).
global uniform mat4 hyp_view_m;
global uniform vec3 hyp_sky_dir;
uniform float klein_scale = 1000.0;
global uniform float hyp_view_dist;
// Lights. Positions are camera-space hyperboloid points; light_col is rgb + range (R).
global uniform int hyp_light_count;
global uniform vec4 hyp_lp0;
global uniform vec4 hyp_lp1;
global uniform vec4 hyp_lp2;
global uniform vec4 hyp_lp3;
global uniform vec4 hyp_lp4;
global uniform vec4 hyp_lp5;
global uniform vec4 hyp_lp6;
global uniform vec4 hyp_lp7;
global uniform vec4 hyp_lp8;
global uniform vec4 hyp_lp9;
global uniform vec4 hyp_lp10;
global uniform vec4 hyp_lp11;
global uniform vec4 hyp_lp12;
global uniform vec4 hyp_lp13;
global uniform vec4 hyp_lp14;
global uniform vec4 hyp_lc0;
global uniform vec4 hyp_lc1;
global uniform vec4 hyp_lc2;
global uniform vec4 hyp_lc3;
global uniform vec4 hyp_lc4;
global uniform vec4 hyp_lc5;
global uniform vec4 hyp_lc6;
global uniform vec4 hyp_lc7;
global uniform vec4 hyp_lc8;
global uniform vec4 hyp_lc9;
global uniform vec4 hyp_lc10;
global uniform vec4 hyp_lc11;
global uniform vec4 hyp_lc12;
global uniform vec4 hyp_lc13;
global uniform vec4 hyp_lc14;
global uniform float hyp_headlamp;
// Meters in one R, for light falloff distances.
global uniform float hyp_r_meters;
uniform vec3 fog_color = vec3(0.085, 0.13, 0.21);
uniform vec3 glow_color = vec3(0.14, 0.18, 0.26);
uniform vec3 deep_color = vec3(0.045, 0.07, 0.15);


// Colors here are what the screen is to show. Forward+ takes a shader's output for linear
// light and makes it brighter, the Compatibility renderer shows it as it is: the last step
// of every shader, so both show the same.
vec3 hyp_out(vec3 c) {
#if CURRENT_RENDERER == RENDERER_COMPATIBILITY
	return c;
#else
	c = max(c, 0.0);
	return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(0.04045, c));
#endif
}

// The other way: what a color on the screen was given as.
vec3 hyp_in(vec3 c) {
#if CURRENT_RENDERER == RENDERER_COMPATIBILITY
	return c;
#else
	c = max(c, 0.0);
	return mix(c * 12.92, 1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, step(0.0031308, c));
#endif
}

float md(vec4 a, vec4 b) { return dot(a.xyz, b.xyz) - a.w * b.w; }

vec3 fogc(vec3 dir) {
	float g = dot(dir, normalize(hyp_sky_dir));
	vec3 c = mix(fog_color, deep_color, 0.55 * max(-g, 0.0));
	return mix(c, glow_color, pow(max(g, 0.0), 6.0) * 0.8 + 0.08 * max(g, 0.0));
}

// Falloff of a light at distance d (R): H³'s inverse square (a sphere's area grows
// like sinh² d), softened near the light, with a smooth cutoff at its range.
float falloff(float d, float s0, float range) {
	float x = sinh(d) / s0;
	return (1.0 - smoothstep(0.6 * range, range, d)) / (1.0 + x * x);
}

// Distance from the camera to the hyperboloid point `h`.
float hyp_dist(vec4 h) {
	return log(h.w + sqrt(max(h.w * h.w - 1.0, 0.0)));
}

// How much a surface point `h` with unit normal `n` faces
// the camera: 1 straight on, 0 at its outline.
float hyp_facing(vec4 h, vec4 n) {
	vec4 e = vec4(0.0, 0.0, 0.0, 1.0) - h.w * h;
	float el = md(e, e);
	return el > 1e-14 ? clamp(md(n, e) * inversesqrt(el), -1.0, 1.0) : 1.0;
}

// The light of lamps and of the headlamp on it.
vec3 hyp_lamps(vec4 h, float d, vec4 n, float head) {
	// Headlamp: a spotlight from the camera along -Z.
	vec3 lit = vec3(0.0);
	if (hyp_headlamp > 0.0) {
		float cone = smoothstep(0.83, 0.93, dot(normalize(h.xyz), vec3(0.0, 0.0, -1.0)));
		lit += vec3(1.0, 0.95, 0.85) * 1.6 * hyp_headlamp * cone * max(head, 0.0) * falloff(d, 10.0 / hyp_r_meters, 80.0 / hyp_r_meters);
	}
	vec4 light_pos[15] = vec4[](hyp_lp0, hyp_lp1, hyp_lp2, hyp_lp3, hyp_lp4, hyp_lp5, hyp_lp6, hyp_lp7, hyp_lp8, hyp_lp9, hyp_lp10, hyp_lp11, hyp_lp12, hyp_lp13, hyp_lp14);
	vec4 light_col[15] = vec4[](hyp_lc0, hyp_lc1, hyp_lc2, hyp_lc3, hyp_lc4, hyp_lc5, hyp_lc6, hyp_lc7, hyp_lc8, hyp_lc9, hyp_lc10, hyp_lc11, hyp_lc12, hyp_lc13, hyp_lc14);
	for (int i = 0; i < hyp_light_count; i++) {
		vec4 L = light_pos[i];
		float dl = acosh(max(-md(h, L), 1.0));
		vec4 l = L + md(L, h) * h;
		float ll = md(l, l);
		float lam = ll > 1e-20 ? clamp(md(n, l) * inversesqrt(ll), 0.0, 1.0) : 1.0;
		lit += light_col[i].rgb * 1.4 * lam * falloff(dl, 6.0 / hyp_r_meters, light_col[i].w);
	}
	return lit;
}

// The light of the night sky, where no fruit shines.
const vec3 NIGHT = vec3(0.075, 0.10, 0.17);
// The light of a fruit.
const vec3 FRUIT = vec3(1.0, 0.83, 0.58);
// The light of mushrooms: the only one there is deep in the wood.
const vec3 GLOW = vec3(0.42, 0.85, 1.0);

// How bright fruits make a surface with normal `n`. `shine` is the sum of the directions to
// them times their strength, and `all` that of the strengths: a quarter of the light comes
// round corners.
global uniform float hyp_shadow_strength;

float hyp_shine(vec4 n, vec4 shine, float all) {
	// a pixel whose normal is off must not outshine the fruits: the glow would show it
	all = max(all, 0.0);
	float facing = clamp(md(n, shine), 0.0, all);
	return mix(all, facing, 0.75 * hyp_shadow_strength);
}

// The color of a surface point `h` with unit normal `n`, before the haze. `kind` is a
// mesh material: above 0.75 it glows. `open` says how open to the sky the point is: 1
// outside, 0 deep in a dug cave. `e` is from hyp_shine.
vec3 hyp_lit(vec4 h, float d, vec4 n, vec3 base, float kind, float open, float e) {
	float head = hyp_facing(h, n);
	if (kind > 0.9) { // fruits and lamps
		// hot in the middle; more than 1 is what glows around it (see main.gd)
		return mix(1.1 * base * base, 1.7 * mix(base, vec3(1.0), 0.3), pow(max(head, 0.0), 1.5));
	}
	if (kind > 0.4) { // caps of mushrooms: pale rims, not as hot as a fruit
		return base * (0.75 + 0.75 * max(head, 0.0));
	}
	// how open the place is counts already in `e` (see shine.rs)
	vec3 light = 2.3 * e / (1.0 + 0.9 * e) * mix(GLOW, FRUIT, open);
	return base * (open * NIGHT * (0.8 + 0.2 * head) + light + hyp_lamps(h, d, n, head));
}

// Fade `col` into the sky's color with distance.
vec3 hyp_haze(vec3 col, vec4 h, float d, bool glows, float open) {
	// you see what glows from farther away
	float f = 1.0 - exp(-d * (glows ? 0.10 : 0.22));
	f = max(f, smoothstep(hyp_view_dist - 1.0, hyp_view_dist, d));
	// underground, the haze is dark too (glowing things keep the sky haze)
	vec3 fog = fogc(normalize(h.xyz)) * (glows ? 1.0 : mix(0.03, 1.0, open));
	return mix(col, fog, clamp(f, 0.0, 1.0));
}

// Brush outline: the ball the next dig scoop takes (camera coordinates, radius in R;
// radius 0 hides it), and whether the fill button is held (changes its color).
global uniform vec4 hyp_brush;
global uniform float hyp_brush_r;
global uniform float hyp_brush_fill;

// Distance between two nearby hyperboloid points without the precision loss of
// acosh(-<a,b>) in 32-bit floats: from the chord, with w - 1 = |xyz|² / (w + 1).
float hdist_near(vec4 a, vec4 b) {
	vec3 dx = a.xyz - b.xyz;
	float dw = dot(a.xyz, a.xyz) / (a.w + 1.0) - dot(b.xyz, b.xyz) / (b.w + 1.0);
	float chord = sqrt(max(dot(dx, dx) - dw * dw, 0.0));
	return 2.0 * asinh(0.5 * chord);
}

// `col` with the ring where the ball of the next scoop meets the surface, and a faint tint
// inside it.
vec3 hyp_ring(vec3 col, vec4 h) {
	if (hyp_brush_r <= 0.0) {
		return col;
	}
	float db = hdist_near(h, hyp_brush) - hyp_brush_r;
	// about two pixels wide at any distance
	float aa = max(fwidth(db), 1e-9);
	float ring = 1.0 - smoothstep(1.0 * aa, 2.0 * aa, abs(db));
	float inside = 1.0 - smoothstep(0.0, aa, db);
	vec3 bc = mix(vec3(0.35, 0.9, 1.0), vec3(0.45, 1.0, 0.45), hyp_brush_fill);
	return mix(col, bc, 0.85 * ring) + bc * 0.07 * inside;
}

// Voxel terrain is shaded flat, a facet per triangle: the face normal is the tangent
// direction Minkowski-orthogonal to the point and its screen-space derivatives (both
// tangent to the flat Klein triangle). `vh` is `h` as it comes from the vertices, `n` the
// normal that does come from them.
vec4 hyp_flat(vec4 h, vec4 vh, vec4 n) {
	vec4 a = h;
	vec4 b = dFdx(vh);
	vec4 c = dFdy(vh);
	vec4 f;
	f.x = a.y * (b.z * c.w - b.w * c.z) - a.z * (b.y * c.w - b.w * c.y) + a.w * (b.y * c.z - b.z * c.y);
	f.y = -(a.x * (b.z * c.w - b.w * c.z) - a.z * (b.x * c.w - b.w * c.x) + a.w * (b.x * c.z - b.z * c.x));
	f.z = a.x * (b.y * c.w - b.w * c.y) - a.y * (b.x * c.w - b.w * c.x) + a.w * (b.x * c.y - b.y * c.x);
	f.w = -(a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x) + a.z * (b.x * c.y - b.y * c.x));
	f.w = -f.w; // lower the index: Minkowski-orthogonal instead of Euclidean
	f += md(f, h) * h;
	float fl = md(f, f);
	if (fl > 1e-30) {
		f *= inversesqrt(fl);
		return md(f, n) < 0.0 ? -f : f;
	}
	return n;
}

// Surfaces are drawn in square texels of this size (m) up close. They are twice as large
// from `coarse_m` (m) on, four times from twice as far, and so on, like the voxels.
uniform float texel_m = 0.15;
uniform float coarse_m = 14.0;

// How the middle of the texel that a pixel is in lies from it.
struct Texel {
	// in texels, and in pixels of the screen
	vec2 to_mid;
	vec2 off;
	// how much texels show: not once they are too small to see
	float shown;
};

// The texel at `x`, counted in texels; `dx` and `dy` are how far the next pixels are.
Texel texel_at(vec2 x, vec2 dx, vec2 dy) {
	// on what you look along they get too small in one direction first
	vec2 shown = 1.0 - smoothstep(vec2(0.5), vec2(1.0), sqrt(dx * dx + dy * dy));
	Texel t;
	t.shown = shown.x * shown.y;
	t.to_mid = (floor(x) + 0.5 - x) * shown;
	float det = dx.x * dy.y - dx.y * dy.x;
	t.off = abs(det) > 1e-12 ? vec2(t.to_mid.x * dy.y - t.to_mid.y * dy.x, dx.x * t.to_mid.y - dx.y * t.to_mid.x) / det : vec2(0.0);
	t.off = clamp(t.off, vec2(-60.0), vec2(60.0));
	return t;
}

// A number from 0 to 1 for each texel.
float dice(ivec2 x, int seed) {
	uvec3 v = uvec3(uint(x.x), uint(x.y), uint(seed)) * uvec3(1597334677u, 3812015801u, 2798796415u);
	uint n = (v.x ^ v.y ^ v.z) * 1597334677u;
	n ^= n >> 15u;
	return float((n * 2246822519u) >> 8u) / 16777215.0;
}

// How often the texels at `x` are to be doubled, `d` (R) from the camera, if they are of the
// smallest size up to `from` (m) and there are at most `most` levels. All of a large texel is
// large or all of it is not, and where it changes neighbours don't agree: no line shows.
int level_at(vec2 x, vec2 dx, vec2 dy, float d, float from, int most) {
	float far = log2(max(d * hyp_r_meters / from, 1e-3)) + 1.0;
	// larger, too, where you look along the surface: else they would be too thin to show there
	vec2 foot = sqrt(dx * dx + dy * dy);
	far = max(far, min(log2(max(max(foot.x, foot.y), 1e-6)) + 1.6, max(far, 0.0) + 3.0));
	vec2 slope = vec2(dFdx(far), dFdy(far));
	for (int k = min(int(floor(far)) + 1, most); k > 0; k--) {
		float big = exp2(float(k));
		Texel t = texel_at(x / big, dx / big, dy / big);
		float mid = far + clamp(dot(slope, t.off), -0.5, 0.5);
		if (mid + 0.7 * dice(ivec2(floor(x / big)), 60 + k) - 0.35 >= float(k)) {
			return k;
		}
	}
	return 0;
}

// The part of `v` across the side `axis` of a cube, and back.
vec2 across(vec3 v, int axis) {
	return axis == 0 ? v.yz : (axis == 1 ? v.zx : v.xy);
}
vec3 on_side(vec2 q, float m, int axis) {
	return axis == 0 ? vec3(m, q) : (axis == 1 ? vec3(q.y, m, q.x) : vec3(q, m));
}

// `x` in so many tones to 1, like in a small palette. Between two of them it is not cut off
// quite sharply: a whole texel can lie there, and rounding would make its pixels differ.
float tones(float x, float many) {
	x *= many;
	return (floor(x) - 0.5 + smoothstep(0.0, 0.25, fract(x))) / many;
}

// The point `p` of a cell in upper half-space, where its texels are lined up.
vec3 half_space(vec4 p) {
	float z = 1.0 / (p.w - p.z);
	return vec3(p.xy * z, z);
}

// The direction `n` at the point `p` of a cell, there.
vec3 half_space_dir(vec4 p, vec3 n) {
	float z = 1.0 / (p.w - p.z);
	float dz = z * z * (n.z - dot(n, p.xyz) / p.w);
	return vec3(n.xy * z + p.xy * dz, dz);
}

// Where a pixel is in what was cut open.
struct Grain {
	// its texel, on the side of a cube that the surface faces most, and which side
	ivec2 texel;
	int side;
	float shown;
	// the middle of that texel, and how deep in the wood that is (m)
	vec3 at;
	float deep;
	// how large what can be seen must be (m)
	float px;
};

// `x` is from half_space and `n` from half_space_dir, `deep` in R.
Grain grain_at(vec3 x, vec3 n, float deep, float d) {
	// a cell is from 1 to 2 high there, so its texels are only about as large as others
	float m = hyp_r_meters / 1.45;
	x *= m;
	deep *= hyp_r_meters;
	vec3 ax = dFdx(x);
	vec3 ay = dFdy(x);
	// not from ax and ay: where two sides are as good, rounding would choose for each pixel
	n = abs(n);
	Grain g;
	g.side = n.x > n.y ? (n.x > n.z ? 0 : 2) : (n.y > n.z ? 1 : 2);
	vec2 q = across(x, g.side) / texel_m;
	vec2 dx = across(ax, g.side) / texel_m;
	vec2 dy = across(ay, g.side) / texel_m;
	float big = exp2(float(level_at(q, dx, dy, d, coarse_m, 10)));
	q /= big;
	Texel t = texel_at(q, dx / big, dy / big);
	g.texel = ivec2(floor(q));
	g.shown = t.shown;
	g.at = x + ax * t.off.x + ay * t.off.y;
	g.deep = deep + dot(vec2(dFdx(deep), dFdy(deep)), t.off);
	g.px = max(length(abs(ax) + abs(ay)), 0.9 * texel_m * big * t.shown);
	return g;
}

// How much of something `wide` (m) can still be seen.
float seen(float wide, float px) {
	return smoothstep(1.5, 4.0, wide / max(px, 1e-9));
}

// A smooth number from -1 to 1 that has no direction, lumps of about `wide` (m).
float lumps(vec3 at, float wide) {
	at *= 3.0 / wide;
	return (sin(at.x + 1.7 * sin(0.6 * at.y + 0.3 * at.z)) + sin(at.y + 1.6 * sin(0.7 * at.z + 1.0)) + sin(at.z + 1.8 * sin(0.5 * at.x + 2.0))) / 3.0;
}

// Growth rings `wide` (m) apart, each of a tone of its own (-0.5 to 0.5) and darker toward its
// end. Lines of one or two texels would fall apart into dots, so where what can be seen must be
// large (`px`) there are fewer and wider rings.
float rings(float deep, float wide, float px) {
	wide *= exp2(max(ceil(log2(4.0 * px / wide)), 0.0));
	// no two years are alike
	float x = deep / wide;
	x += 0.30 * sin(1.1 * x) + 0.10 * sin(2.9 * x);
	float year = floor(x);
	return 0.8 * (dice(ivec2(int(year), 5), 50) - 0.5) + 0.3 - 0.8 * smoothstep(0.55, 0.65, x - year);
}

// What is drawn on the material `kind` (see materials.rs) where it was cut open: its color
// is to be multiplied by that. It is about 1 on average.
vec3 grain(Grain g, int kind) {
	float rough = g.shown * (dice(g.texel, 20 + g.side) - 0.5);
	float broad = lumps(g.at, 9.0);
	float tone = 1.0;
	if (kind == 0) { // wood: wide pale rings, that show as lines where it is cut lengthwise
		tone += 0.05 * broad + 0.16 * rough + 0.30 * rings(g.deep + 0.35 * broad, 0.9, g.px);
	} else if (kind == 2) { // heartwood: narrow dark rings, and cracks
		float s = seen(0.45, g.px);
		float crack = smoothstep(0.93, 0.97, 1.0 - abs(lumps(g.at + 40.0, 5.0))) * smoothstep(0.1, 0.4, lumps(g.at + 90.0, 7.0));
		tone += 0.08 * broad + 0.18 * rough + 0.34 * rings(g.deep + 0.25 * broad, 0.75, g.px) - 0.30 * s * crack;
	} else if (kind == 3) { // resin: clouds and small bubbles
		float cloud = lumps(g.at, 2.2) + 0.5 * lumps(g.at + 17.0, 0.9);
		float bubble = step(0.985, dice(g.texel, 30 + g.side)) * g.shown;
		tone += 0.16 * seen(0.9, g.px) * cloud + 0.10 * rough + 0.55 * bubble;
	} else if (kind == 4) { // packed: chips that lie in rows, every other one shifted
		ivec2 chip = ivec2((g.texel.x + 3 * (g.texel.y >> 1 & 1) + int(8.0 * dice(ivec2(g.texel.y >> 1, 0), 40))) / 5, g.texel.y >> 1);
		float s = g.shown;
		tone += s * 0.42 * (dice(chip, 41 + g.side) - 0.5) + 0.14 * rough - 0.05 * broad;
	} else if (kind == 5) { // burl: a few wide rings around each of many eyes
		float curl = lumps(g.at, 6.0);
		float eye = smoothstep(0.66, 0.72, abs(curl));
		tone += 0.16 * rough + 0.34 * rings(1.7 * curl + 0.2 * g.deep, 0.6, g.px) - 0.22 * eye;
	} else { // bark without ridges
		tone += 0.08 * broad + 0.20 * rough;
	}
	tone = mix(tone, tones(tone, 11.0), g.shown);
	return vec3(pow(max(tone, 0.0), 1.6));
}
