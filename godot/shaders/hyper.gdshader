// Hyperbolic world shader.
//
// Vertices carry hyperboloid positions (CUSTOM0) and 4D normals (CUSTOM1) in the
// chart of some cell. Each cell's material carries that chart -> player-chart matrix
// as four uniforms (c0..c3); all meshes of a cell share it. Per-instance uniforms
// would be simpler, but Godot keeps those in one fixed-size buffer that thousands of
// meshes overflow, and meshes past the limit then draw in the wrong place. What
// changes every frame (camera, lights) is in global uniforms, set once per frame.
// The camera, lights and haze are in the shared include.
shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled, shadows_disabled, skip_vertex_transform;
#include "res://shaders/hyper_common.gdshaderinc"

uniform vec4 c0;
uniform vec4 c1;
uniform vec4 c2;
uniform vec4 c3;
// Tube bark nearer than this (R) is hidden where the voxel terrain is complete and
// fine enough to draw the branch (see the fragment shader).
global uniform float hyp_tube_hide;
// Nearer than this (R) you see through resin.
global uniform float hyp_clear_dist;
// Voxel level of detail keeps the voxel size at d below about d / 40, so a branch
// thicker than 2.5 voxels (radius > d * tube_res) is drawn faithfully by voxels.
uniform float tube_res = 0.0625;
// The light of the fruits on what moves (the avatar), in camera space: see shine_on() in
// core/src/world/lights.rs. What stands still has it in its vertices.
uniform vec4 moving_light = vec4(0.0);

varying vec4 vh;
varying vec4 vn;
varying vec4 vex;
// how far along its branch, in the radius it has at each place on the way
varying float vrun;
varying vec4 vcol;
varying vec4 vshine;
varying float vall;
// the radius of a clump of leaves
varying flat float vsize;

// Grey brush strokes, half on average (see gd/src/dabs.rs).
uniform sampler2D dabs : repeat_enable, filter_linear_mipmap;

// The dabs at `at`, a direction from the middle of a clump, `size` tiles to its radius:
// -0.5 to 0.5, and nothing where they are too small to see. `side` says how much of each
// of the three planes they are painted on, `px` how far apart two pixels are.
float dab(vec3 at, vec3 side, float size, float px) {
	if (px * size > 0.5) {
		return 0.0;
	}
	vec3 q = at * size;
	float lod = log2(max(px * size * 256.0, 1e-6));
	vec3 t = vec3(textureLod(dabs, q.yz, lod).r, textureLod(dabs, q.zx + 0.31, lod).r, textureLod(dabs, q.xy + 0.67, lod).r);
	return dot(t, side) - 0.5;
}

// Bark, what grows on it and leaves are drawn in square texels, all of about the same size
// (m): on bark lined up with the branch, on a clump of leaves with the sides of a cube around
// it. You walk on bark, but see most leaves from afar, so theirs are larger.
uniform float texel_m = 0.15;
uniform float leaf_texel_m = 1.6;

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

// So many texels of `size` (m) fit in `wide` (R): 1, 2, 4 and so on. Where something gets so
// thin that this halves, their edges still meet.
float texels_in(float wide, float size) {
	return exp2(floor(log2(max(wide * hyp_r_meters / size, 1.0)) + 0.5));
}

// Where a pixel is on its branch.
struct Bark {
	// How far along the branch, measured by how thick it is at each place on the way, and
	// around it (radians): in the middle of a texel, where those are large enough to see.
	vec2 at;
	// the same measured by its thickest part, like the ridges in its shape
	float along;
	ivec2 texel;
	float shown;
	vec2 off;
};

// `run` and `along` it and `turn` around it, in whole turns, where its radius is `r`.
Bark bark_at(float run, float along, float turn, float r) {
	float around = texels_in(6.2831853 * r, texel_m);
	vec2 unit = around * vec2(1.0 / 6.2831853, 1.0);
	vec2 x = vec2(run, turn) * unit;
	Texel t = texel_at(x, dFdx(vec2(run, turn)) * unit, dFdy(vec2(run, turn)) * unit);
	ivec2 i = ivec2(floor(x));
	i.y = int(mod(float(i.y), around));
	along += dot(vec2(dFdx(along), dFdy(along)), t.off);
	return Bark((x + t.to_mid) / unit * vec2(1.0, 6.2831853), along, i, t.shown, t.off);
}

// A number from 0 to 1 for each texel.
float dice(ivec2 x, int seed) {
	uvec3 v = uvec3(uint(x.x), uint(x.y), uint(seed)) * uvec3(1597334677u, 3812015801u, 2798796415u);
	uint n = (v.x ^ v.y ^ v.z) * 1597334677u;
	n ^= n >> 15u;
	return float((n * 2246822519u) >> 8u) / 16777215.0;
}

// How light ridged bark is there, seen from `d` away. The four largest sizes are those that
// are its shape, too (see bark.rs). The others are only drawn.
const float RIDGES[7] = float[7](10.0, 34.0, 118.0, 410.0, 1430.0, 5000.0, 17000.0);
const float DARK[7] = float[7](0.25, 0.4, 0.45, 0.45, 0.4, 0.4, 0.35);

// How far the two nearest cracks of one size are: 0 in one, 1 in the middle of a ridge. `a`
// is how far along the branch it is, the rest is as in bark.rs.
vec2 cracks(float a, float turned, float n, float turn, float i) {
	float lean = a * n / 13.0;
	float w = 0.9 * sin(0.7 * lean + 3.0 * sin(turned) + i);
	float x = 0.5 * n * turned + turn;
	return vec2(abs(sin(x + lean + w)), abs(sin(x - 0.8 * lean + 1.3 * w + 1.0)));
}

float bark_ridges(Bark b, float r, float d) {
	float light = 1.0;
	float turn = 0.0;
	for (int i = 0; i < 7; i++) {
		float n = RIDGES[i];
		float wide = 6.2831853 * r / n;
		// not narrower than a few texels, nor than a few pixels
		float shown = clamp(wide * hyp_r_meters / (4.0 * texel_m) - 1.0, 0.0, 1.0) * clamp(wide / max(d, 1e-6) * 300.0 - 0.6, 0.0, 1.0);
		if (shown == 0.0) {
			// as dark as they are on average
			light *= 1.0 - DARK[i] * 0.187;
			continue;
		}
		// Those in its shape are drawn where they are. They get longer than they should
		// where a branch is thin, so what is only drawn doesn't follow them there.
		float shape = i < 4 ? clamp((wide - 0.0015) / 0.0025, 0.0, 1.0) : 0.0;
		vec2 from = shape < 1.0 ? cracks(b.at.x, b.at.y, n, turn, float(i)) : vec2(0.0);
		from = shape > 0.0 ? mix(from, cracks(b.along, b.at.y, n, turn, float(i)), shape) : from;
		float crack = pow(max(1.0 - min(from.x, from.y), 0.0), 5.0);
		light *= 1.0 - DARK[i] * mix(0.187, crack, shown);
		turn += 0.6 * from.x;
	}
	return 0.45 + 0.85 * light;
}

// What grows on ridged bark: high where there is moss, low where there is lichen.
const float PATCHES[7] = float[7](3.0, 11.0, 37.0, 129.0, 451.0, 1580.0, 5500.0);
const float HIGH[7] = float[7](0.45, 0.4, 0.35, 0.35, 0.35, 0.25, 0.2);

float bark_patches(vec2 at, float r, float d) {
	float sum = 0.0;
	for (int i = 0; i < 7; i++) {
		float n = PATCHES[i];
		float wide = 6.2831853 * r / n;
		float shown = clamp(wide * hyp_r_meters / (4.0 * texel_m) - 1.0, 0.0, 1.0) * clamp(wide / max(d, 1e-6) * 100.0 - 0.6, 0.0, 1.0);
		if (shown == 0.0) {
			break;
		}
		float l = at.x * n;
		float one = sin(n * at.y + 1.9 * sin(0.35 * l + float(i)));
		float two = sin(0.6 * l + 1.7 * sin(floor(0.5 * n) * at.y + 2.0 * float(i)));
		sum += HIGH[i] * shown * one * two;
	}
	return sum;
}

// Ridged bark of the color `base`, with moss where little light falls on it, and lichen
// where a fruit shines on it. `to_light` is 1 where it faces the light and -1 on the far
// side; `all` is how much there is.
vec3 bark(Bark b, vec3 base, float r, float d, float to_light, float all, float open) {
	float light = bark_ridges(b, r, d);
	float patches = bark_patches(b.at, r, d);
	float rough = b.shown * (dice(b.texel, 1) - 0.5);
	// short streaks along the grain, in every row at other places
	int row = b.texel.y;
	int start = int(16.0 * dice(ivec2(row, 0), 2));
	float streak = b.shown * (dice(ivec2((b.texel.x + start) >> 3, row), 3) - 0.5);
	// few tones, like in a small palette
	float tone = light + 0.10 * rough + 0.20 * streak;
	tone = mix(tone, (floor(tone * 9.0) + 0.5) / 9.0, b.shown);
	vec3 col = base * pow(max(tone, 0.0), 2.2);
	float dark = 0.5 - 0.5 * to_light;
	float soft = mix(0.12, 0.02, b.shown);
	float moss = smoothstep(0.0, soft, patches + 0.9 * dark - 0.75 + 0.22 * rough);
	float lichen = smoothstep(0.0, soft, 0.7 * (1.0 - dark) - patches - 0.93 + 0.22 * rough) * smoothstep(0.03, 0.2, all);
	// cracks in the bark stay dark under both
	float under = min(1.1 * pow(light, 2.2), 1.5);
	float tuft = dice(b.texel >> 1, 4) + dice(b.texel, 5) - 1.0;
	tuft = 1.0 + 0.55 * b.shown * floor(tuft * 2.0 + 0.5) / 2.0;
	col = mix(col, vec3(0.06, 0.17, 0.025) * under * tuft, 0.9 * moss * open);
	return mix(col, vec3(0.30, 0.36, 0.22) * under * mix(1.0, tuft, 0.6), 0.8 * lichen * open);
}

// The part of `v` across the side `axis` of a cube, and back.
vec2 across(vec3 v, int axis) {
	return axis == 0 ? v.yz : (axis == 1 ? v.zx : v.xy);
}
vec3 on_side(vec2 q, float m, int axis) {
	return axis == 0 ? vec3(m, q) : (axis == 1 ? vec3(q.y, m, q.x) : vec3(q, m));
}

// A clump of leaves, painted: the light on it falls in four tones, cool in the shade and
// warm by a fruit, and the dabs move the edges between them. No light has a gradient.
// `at` is the direction from its middle, `r` its radius.
vec3 painted(vec4 h, float d, vec4 n, vec3 base, vec3 at, float r, float open, float e) {
	at = normalize(at);
	vec3 ax = dFdx(at);
	vec3 ay = dFdy(at);
	float px = length(abs(ax) + abs(ay));
	float head = hyp_facing(h, n);
	// Its texels, on the side of the cube that it lies on. Angles instead of lengths make
	// those at the corners as large as those in the middle.
	vec3 big = abs(at);
	int axis = big.x > big.y ? (big.x > big.z ? 0 : 2) : (big.y > big.z ? 1 : 2);
	float m = at[axis];
	vec2 q = across(at, axis) / m;
	float half_side = 0.7853982;
	float many = texels_in(half_side * r, leaf_texel_m);
	vec2 unit = many / half_side / (1.0 + q * q);
	vec2 x = atan(q) / half_side * many;
	Texel t = texel_at(x, unit * (across(ax, axis) - q * ax[axis]) / m, unit * (across(ay, axis) - q * ay[axis]) / m);
	at = normalize(on_side(tan((x + t.to_mid) / many * half_side), 1.0, axis)) * sign(m);
	// a texel is all of one tone, and is cut off whole
	e = max(e + dot(vec2(dFdx(e), dFdy(e)), t.off), 0.0);
	float whole = clamp(head + dot(vec2(dFdx(head), dFdy(head)), t.off), -1.0, 1.0);
	px = max(px, half_side / many * t.shown);
	float leaf = t.shown * (dice(ivec2(floor(x)) + 4096, 6 + axis + (m > 0.0 ? 3 : 0)) - 0.5);

	vec3 side = pow(abs(at), vec3(8.0));
	side /= side.x + side.y + side.z;
	// no two clumps have the same dabs
	at += fract(base.g * vec3(91.7, 57.3, 33.1)) * 4.0;
	float broad = dab(at, side, 0.7, px);
	float mid = dab(at, side, 2.3, px);
	float fine = dab(at, side, 7.0, px);
	// The outline is ragged and round, however few triangles the ball has. Close to it
	// you look along its surface, so there less is cut off.
	float rim = (0.26 + 0.35 * mid + 0.35 * fine) * smoothstep(0.0, 0.25, d);
	float small = 0.6 * dab(at, side, 22.0, px) + 0.4 * dab(at, side, 70.0, px);
	// however near a fruit is, only single dabs get the brightest tone
	float l = min(1.5 * sqrt(e) - 0.5, 0.55) + 0.6 * broad + 0.6 * mid + 0.5 * fine + 0.5 * small + 0.3 * leaf;
	float soft = 0.02 + 0.7 * (1.0 - t.shown) * fwidth(l);
	vec3 col = mix(base, vec3(0.01, 0.06, 0.17), 0.7);
	col = mix(col, base, smoothstep(-soft, soft, l + 0.20));
	col = mix(col, mix(base, vec3(0.50, 0.66, 0.10), 0.6), smoothstep(-soft, soft, l - 0.26));
	col = mix(col, mix(base, vec3(1.0, 0.90, 0.32), 0.85), smoothstep(-soft, soft, l - 0.92));
	// single strokes show within a tone, too
	col *= 1.0 + 0.22 * mid + 0.30 * fine + 0.35 * small + 0.25 * leaf;
	// From outside, what faces away is only a sliver beyond the rim. You can be inside a
	// near one.
	if ((d < 0.25 ? abs(whole) : whole) < rim) {
		discard;
	}
	return col * open * (0.13 + 1.08 * smoothstep(0.0, 0.5, e)) + mix(base, col, 0.5) * hyp_lamps(h, d, n, head);
}

void vertex() {
	mat4 chart = mat4(c0, c1, c2, c3);
	vh = hyp_view_m * (chart * CUSTOM0);
	// a tangent vector's last number follows from the others (see shine.rs)
	vn = hyp_view_m * (chart * vec4(CUSTOM1.xyz, dot(CUSTOM1.xyz, CUSTOM0.xyz) / CUSTOM0.w));
	vex = CUSTOM2;
	vrun = CUSTOM1.w;
	vsize = length(CUSTOM2.xyw);
	vcol = COLOR;
	vec4 lit = vec4(CUSTOM3.xyz, dot(CUSTOM3.xyz, CUSTOM0.xyz) / CUSTOM0.w);
	vshine = hyp_view_m * (chart * lit);
	vshine += vec4(moving_light.xyz, dot(moving_light.xyz, vh.xyz) / vh.w);
	vall = CUSTOM3.w + moving_light.w;
	POSITION = PROJECTION_MATRIX * vec4(vh.xyz * klein_scale, vh.w);
}

void fragment() {
	vec4 h = vh * inversesqrt(max(vh.w * vh.w - dot(vh.xyz, vh.xyz), 1e-30));
	float d = hyp_dist(h);
	float mat = vex.z;
	// Thinner branches keep their tube as well: it sits just inside the voxel surface,
	// so it only shows where coarse voxels are too blocky to draw the branch whole.
	// The stand-ins for drips of resin would show inside the clear ones.
	bool drip = mat > 0.07 && mat < 0.1 && d < hyp_clear_dist;
	if (mat < 0.1 && d < hyp_tube_hide && (drip || vex.w > d * tube_res)) {
		discard;
	}
	vec4 n = vn + md(vn, h) * h;
	n *= inversesqrt(max(md(n, n), 1e-30));
	vec4 smooth_n = n;
	if (mat > 0.1 && mat < 0.4) {
		n = hyp_flat(h, vh, n);
	}
	// At an outline a pixel's middle can lie outside the triangle, and its color below 0:
	// pow() makes that no number at all, and the glow a white blob.
	vec3 base = pow(max(vcol.rgb, 0.0), vec3(2.2));
	// How open to the sky this point is: 1 outside, 0 deep in a dug cave.
	float open = clamp(vcol.a, 0.0, 1.0);
	// how much of it is ridged bark
	float ridged = mat > 0.1 ? (mat < 0.4 ? clamp(10.0 * (mat - 0.25), 0.0, 1.0) : 0.0) : (mat > 0.02 && mat <= 0.07 ? 1.0 : 0.0);
	if (ridged > 0.001) {
		Bark b = bark_at(vrun, vex.x / 1.5, vex.y, vex.w);
		float all = max(vall, 0.0);
		float to_light = md(smooth_n, vshine) / (all + 0.05);
		// one amount of light for each texel, too
		to_light += dot(vec2(dFdx(to_light), dFdy(to_light)), b.off);
		base = mix(base, bark(b, base, vex.w, d, clamp(to_light, -1.0, 1.0), all, open), ridged);
	} else if (mat <= 0.02) { // plates and cracks in the branch's own coordinates
		float a = vex.x;
		float t = vex.y * 6.2831853;
		float plates = sin(a * 2.1 + 2.4 * sin(t * 7.0 + a * 0.6)) * sin(t * 13.0 + 1.7 * sin(a * 1.3));
		base *= 0.8 + 0.2 * smoothstep(-0.6, 0.6, plates);
	}
	float e = hyp_shine(n, vshine, vall);
	vec3 col = mat > 0.4 && mat < 0.75 ? painted(h, d, n, base, vec3(vex.x, vex.y, vex.w), vsize, open, e)
		: hyp_lit(h, d, n, base, mat, open, e);
	if (mat < 0.75) {
		col = hyp_ring(col, h);
	}
	ALBEDO = hyp_out(hyp_haze(col, h, d, mat > 0.75, open));
}
