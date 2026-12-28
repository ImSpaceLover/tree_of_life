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
// The nearest current: its point nearest to the eye, and its way there. No current: 0.
global uniform vec4 hyp_flow;
global uniform vec4 hyp_flow_way;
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
// of voxels: how deep they lie in the wood (R), and which material they are
varying float vdeep;
varying flat float vkind;
// where they are in their cell (see grain_at)
varying vec3 vhalf;
varying vec3 vfaces;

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
uniform float leaf_texel_m = 1.6;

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
	// how large its texels are (m)
	float size;
};

// `run` and `along` it and `turn` around it, in whole turns, where its radius is `r`, seen
// from `d` away.
Bark bark_at(float run, float along, float turn, float r, float d) {
	float around = texels_in(6.2831853 * r, texel_m);
	vec2 unit = around * vec2(1.0 / 6.2831853, 1.0);
	vec2 x = vec2(run, turn) * unit;
	vec2 dx = dFdx(vec2(run, turn)) * unit;
	vec2 dy = dFdy(vec2(run, turn)) * unit;
	// four go around even the thinnest twig
	float big = exp2(float(level_at(x, dx, dy, d, coarse_m, int(log2(around) - 1.5))));
	x /= big;
	unit /= big;
	around /= big;
	Texel t = texel_at(x, dx / big, dy / big);
	ivec2 i = ivec2(floor(x));
	i.y = int(mod(float(i.y), around));
	along += dot(vec2(dFdx(along), dFdy(along)), t.off);
	return Bark((x + t.to_mid) / unit * vec2(1.0, 6.2831853), along, i, t.shown, t.off, texel_m * big);
}

// How light ridged bark is there, seen from `d` away. The four largest sizes are those that
// are its shape, too (see bark.rs). The others are only drawn.
const float RIDGES[7] = float[7](10.0, 34.0, 118.0, 410.0, 1430.0, 5000.0, 17000.0);
const float DARK[7] = float[7](0.25, 0.4, 0.45, 0.45, 0.4, 0.4, 0.35);

// Cracks that are only drawn go away from here to here (m).
const vec2 DRAWN_M = vec2(20.0, 70.0);

// How far the two nearest cracks of one size are: 0 in one, 1 in the middle of a ridge. `a`
// is how far along the branch it is, the rest is as in bark.rs.
vec2 cracks(float a, float turned, float n, float turn, float i) {
	float lean = a * n / 13.0;
	float w = 0.9 * sin(0.7 * lean + 3.0 * sin(turned) + i);
	float x = 0.5 * n * turned + turn;
	return vec2(abs(sin(x + lean + w)), abs(sin(x - 0.8 * lean + 1.3 * w + 1.0)));
}

float bark_ridges(Bark b, float r, float d) {
	// the edges of cracks are frayed: every few texels along them lie a little to one side
	float fray = b.shown * (dice(ivec2(b.texel.x >> 1, b.texel.y), 7) - 0.5) * 1.6 * b.size / (r * hyp_r_meters);
	b.at.y += fray;
	float light = 1.0;
	float turn = 0.0;
	for (int i = 0; i < 7; i++) {
		float n = RIDGES[i];
		float wide = 6.2831853 * r / n;
		float shape = i < 4 ? clamp((wide - 0.0015) / 0.0025, 0.0, 1.0) : 0.0;
		// not narrower than a few texels, nor than a few pixels
		float shown = clamp(wide * hyp_r_meters / (4.0 * b.size) - 1.0, 0.0, 1.0) * clamp(wide / max(d, 1e-6) * 300.0 - 0.6, 0.0, 1.0);
		// from far away you would see that the drawn ones are all alike
		shown *= mix(1.0 - smoothstep(DRAWN_M.x, DRAWN_M.y, d * hyp_r_meters), 1.0, smoothstep(0.5, 1.0, shape));
		if (shown == 0.0) {
			// as dark as they are on average
			light *= 1.0 - DARK[i] * 0.187;
			continue;
		}
		// Those in its shape are drawn where they are. They get longer than they should
		// where a branch is thin, so what is only drawn doesn't follow them there.
		vec2 from = shape < 1.0 ? cracks(b.at.x, b.at.y, n, turn, float(i)) : vec2(0.0);
		from = shape > 0.0 ? mix(from, cracks(b.along, b.at.y, n, turn, float(i)), shape) : from;
		float crack = pow(max(1.0 - min(from.x, from.y), 0.0), 5.0);
		// each is deep in some places and nearly closed in others
		float open = 0.5 + 0.5 * sin(0.21 * n * b.at.x + 2.6 * sin(0.083 * n * b.at.x + 5.0 * b.at.y) + 2.0 * turn + float(i));
		crack *= mix(0.35, 1.45, open);
		light *= 1.0 - DARK[i] * mix(0.187, crack, shown);
		turn += 0.6 * from.x;
	}
	return 0.45 + 0.85 * light;
}

// What grows on ridged bark: high where there is moss, low where there is lichen. So many
// waves go around the branch. Those as wide as a patch should be (m) make the patches, the
// narrower ones fray their edges by pushing them to the side: added to the others, they
// would sprinkle everything with specks. growths.rs has the same sums.
const float PATCHES[8] = float[8](2.0, 5.0, 13.0, 34.0, 89.0, 233.0, 610.0, 1597.0);
const vec4 PATCH_M = vec4(26.0, 60.0, 170.0, 420.0);
const vec4 FRAY_M = vec4(1.5, 3.0, 16.0, 30.0);
const float FRAY = 0.07;

float bark_patches(Bark b, float r) {
	float around = 6.2831853 * r * hyp_r_meters;
	vec2 at = b.at;
	for (int i = 1; i < 8; i++) {
		float n = PATCHES[i];
		float wide = around / n;
		float push = FRAY * smoothstep(FRAY_M.x, FRAY_M.y, wide) * (1.0 - smoothstep(FRAY_M.z, FRAY_M.w, wide));
		// not finer than the texels
		push *= 6.2831853 / n * clamp(wide / (2.0 * b.size) - 1.0, 0.0, 1.0);
		if (push > 0.0) {
			float l = n * at.x;
			at += push * vec2(sin(n * at.y + 0.9 * sin(0.7 * l) + float(i)), sin(0.9 * l + 0.9 * sin(0.31 * l)));
		}
	}
	float sum = 0.0;
	float all = 0.0;
	for (int i = 0; i < 8; i++) {
		float n = PATCHES[i];
		float wide = around / n;
		float high = (i == 0 ? 1.0 : smoothstep(PATCH_M.x, PATCH_M.y, wide)) * (1.0 - 0.75 * smoothstep(PATCH_M.z, PATCH_M.w, wide));
		if (high <= 0.0) {
			break;
		}
		float l = n * at.x;
		float one = sin(n * at.y + 1.9 * sin(0.35 * l + float(i)));
		float two = sin(0.6 * l + 1.7 * sin(floor(0.5 * n) * at.y + 2.0 * float(i)));
		sum += high * one * two;
		all += high * high;
	}
	return sum / sqrt(all);
}

// The thinner a branch, the less grows on it: as much as can on one as thick (radius in m)
// as the second, next to nothing on one as the first. growths.rs has the same sum.
const vec2 THIN_M = vec2(2.5, 80.0);
const float THIN = 1.3;

float bark_thin(float r) {
	return THIN * (1.0 - clamp(log(r * hyp_r_meters / THIN_M.x) / log(THIN_M.y / THIN_M.x), 0.0, 1.0));
}

// Where a current goes through the bark it is greener: from 0 as far (m) from its middle as
// the first to 1 as near as the second. currents.rs has the same numbers.
const vec2 FLOW_M = vec2(60.0, 8.0);
const float GREENER = 0.35;

float bark_flow(vec4 h) {
	if (hyp_flow.w < 0.5) {
		return 0.0;
	}
	float a = md(h, hyp_flow);
	float b = md(h, hyp_flow_way);
	// too far away these numbers are too large to tell a few metres
	float off = sqrt(max(a * a - b * b - 1.0, 0.0)) * hyp_r_meters;
	return GREENER * (1.0 - smoothstep(FLOW_M.y, FLOW_M.x, off)) * (1.0 - smoothstep(3.0, 6.0, h.w));
}

// Ridged bark of the color `base`, with moss where little light falls on it, and lichen
// where a fruit shines on it. `to_light` is 1 where it faces the light and -1 on the far
// side; `all` is how much there is.
vec3 bark(Bark b, vec3 base, float r, float d, float to_light, float all, float open, float flow) {
	float light = bark_ridges(b, r, d);
	float patches = bark_patches(b, r) + flow;
	float rough = b.shown * (dice(b.texel, 1) - 0.5);
	// short streaks along the grain, in every row at other places
	int row = b.texel.y;
	int start = int(16.0 * dice(ivec2(row, 0), 2));
	float streak = b.shown * (dice(ivec2((b.texel.x + start) >> 3, row), 3) - 0.5);
	// plates of bark, three texels wide and of any length, each a little lighter or darker
	int strip = (row + (b.texel.x >> 5 & 1)) / 3;
	int from = int(32.0 * dice(ivec2(strip, 1), 8));
	int plate = (b.texel.x + from) / (5 + int(9.0 * dice(ivec2(strip, 2), 9)));
	float plates = b.shown * (dice(ivec2(plate, strip), 10) - 0.5);
	// few tones, like in a small palette
	float tone = light + 0.10 * rough + 0.16 * streak + 0.22 * plates;
	tone = mix(tone, tones(tone, 9.0), b.shown);
	vec3 col = base * pow(max(tone, 0.0), 2.2);
	float dark = 0.5 - 0.5 * to_light;
	float thin = bark_thin(r);
	float soft = mix(0.12, 0.02, b.shown);
	float moss = smoothstep(0.0, soft, patches + 1.1 * (dark - 0.5) - 0.08 - thin + 0.06 * rough);
	float lichen = smoothstep(0.0, soft, 1.1 * (0.5 - dark) - patches - 0.55 - thin + 0.06 * rough) * smoothstep(0.03, 0.2, all);
	// cracks in the bark stay dark under both
	float under = min(1.1 * pow(light, 2.2), 1.5);
	float tuft = dice(b.texel >> 1, 4) + dice(b.texel, 5) - 1.0;
	tuft = 1.0 + 0.55 * b.shown * floor(tuft * 2.0 + 0.5) / 2.0;
	col = mix(col, vec3(0.06, 0.17, 0.025) * under * tuft, 0.9 * moss * open);
	return mix(col, vec3(0.30, 0.36, 0.22) * under * mix(1.0, tuft, 0.6), 0.8 * lichen * open);
}

// Where a pixel is on something round: its texel, on the side of the cube around it that it
// lies on.
struct Round {
	// the direction from the middle of the shape to that of the texel
	vec3 at;
	ivec2 texel;
	// tells the six sides apart
	int side;
	float shown;
	vec2 off;
	// how far apart two texels are, or two pixels where those are farther
	float px;
};

// `at` is the direction from the middle, `r` how far that is, `size` (m) that of the smallest
// texels and `from` how far away (m) they start to grow.
Round round_at(vec3 at, float r, float d, float size, float from) {
	at = normalize(at);
	vec3 ax = dFdx(at);
	vec3 ay = dFdy(at);
	Round t;
	// Angles instead of lengths make texels at the corners as large as those in the middle.
	vec3 big = abs(at);
	int axis = big.x > big.y ? (big.x > big.z ? 0 : 2) : (big.y > big.z ? 1 : 2);
	float m = at[axis];
	vec2 q = across(at, axis) / m;
	float half_side = 0.7853982;
	float many = texels_in(half_side * r, size);
	vec2 unit = many / half_side / (1.0 + q * q);
	vec2 x = atan(q) / half_side * many;
	vec2 dx = unit * (across(ax, axis) - q * ax[axis]) / m;
	vec2 dy = unit * (across(ay, axis) - q * ay[axis]) / m;
	float twice = exp2(float(level_at(x, dx, dy, d, from, int(log2(many) - 1.5))));
	x /= twice;
	many /= twice;
	Texel one = texel_at(x, dx / twice, dy / twice);
	t.at = normalize(on_side(tan((x + one.to_mid) / many * half_side), 1.0, axis)) * sign(m);
	t.texel = ivec2(floor(x)) + 4096;
	t.side = axis + (m > 0.0 ? 3 : 0);
	t.shown = one.shown;
	t.off = one.off;
	t.px = max(length(abs(ax) + abs(ay)), half_side / many * one.shown);
	return t;
}

// Where the light of a fruit's skin comes from, in its own axes: x runs from the stem to the
// other end.
const vec3 SHINY = vec3(-0.38, 0.80, 0.46);

// The strokes on a fruit at `at`, `size` tiles to its radius, of three sizes. No two fruits
// have the same.
vec3 strokes(Round t, float which, vec3 size) {
	vec3 side = pow(abs(t.at), vec3(8.0));
	side /= side.x + side.y + side.z;
	vec3 on = t.at + fract(which * vec3(91.7, 57.3, 33.1)) * 4.0;
	return vec3(dab(on, side, size.x, t.px), dab(on, side, size.y, t.px), dab(on, side, size.z, t.px));
}

// The brown circle and the ring at the stem, on a skin `col`.
vec3 stem_end(Round t, vec3 col, vec3 ring, vec3 brown, float rough, float soft) {
	// how far from the stem, in turns of half a circle
	float down = acos(clamp(-t.at.x, -1.0, 1.0)) / 3.1415927 + 0.014 * rough;
	col = mix(ring, col, smoothstep(-soft, soft, 4.0 * (down - 0.19)));
	return mix(brown * (1.0 + 0.3 * rough), col, smoothstep(-soft, soft, 4.0 * (down - 0.14)));
}

// The skin of a ripe fruit, painted like leaves: clear steps between a few tones, whose edges
// the dabs make ragged. It is deep on one side, with one large highlight on the other.
vec3 ripe_skin(Round t, vec3 base, float which) {
	float rough = t.shown * (dice(t.texel, 20 + t.side) - 0.5);
	vec3 s = strokes(t, which, vec3(1.1, 3.4, 11.0));
	float l = dot(t.at, SHINY) + dot(s, vec3(0.55, 0.45, 0.25)) + 0.12 * rough;
	float soft = 0.02 + 0.7 * (1.0 - t.shown) * fwidth(l);
	vec3 col = mix(vec3(0.74, 0.17, 0.012), vec3(1.0, 0.40, 0.022), smoothstep(-soft, soft, l + 0.62));
	vec3 light = mix(base, vec3(1.0, 0.82, 0.22), 0.75);
	col = mix(col, light, smoothstep(-soft, soft, l + 0.9 * s.y + 0.4 * s.z + 0.12));
	// single strokes show within a tone, too
	col *= 1.0 + 0.30 * s.y + 0.35 * s.z + 0.12 * rough;
	// the highlight is longer than wide, with a paler rim
	vec3 off = t.at - SHINY;
	off.x *= 0.62;
	float spot = length(off) - 0.16 * s.y - 0.10 * s.z + 0.03 * rough;
	const vec3 PALE = vec3(1.0, 0.97, 0.80);
	col = mix(col, PALE, 0.45 * (1.0 - smoothstep(-soft, soft, spot - 0.40)));
	col = mix(col, PALE, 0.95 * (1.0 - smoothstep(-soft, soft, spot - 0.27)));
	return stem_end(t, col, vec3(0.90, 0.22, 0.012), vec3(0.235, 0.085, 0.026), rough + 2.0 * s.y, soft);
}

// The skin of an unripe one: the tones, the broad strokes and the texels of leaves, but none
// of their bright dabs. It doesn't shine.
vec3 unripe_skin(Round t, vec3 base, float which) {
	float rough = t.shown * (dice(t.texel, 20 + t.side) - 0.5);
	vec3 s = strokes(t, which, vec3(0.7, 2.0, 5.0));
	float l = 0.40 * dot(t.at, SHINY) + dot(s, vec3(0.8, 0.9, 0.45)) + 0.10 * rough;
	float soft = 0.02 + 0.7 * (1.0 - t.shown) * fwidth(l);
	vec3 col = mix(base, vec3(0.01, 0.06, 0.10), 0.70);
	col = mix(col, base, smoothstep(-soft, soft, l + 0.16));
	col = mix(col, mix(base, vec3(0.50, 0.66, 0.10), 0.55), smoothstep(-soft, soft, l - 0.24));
	col *= 1.0 + 0.20 * s.y + 0.15 * s.z + 0.10 * rough;
	return stem_end(t, col, vec3(0.24, 0.17, 0.025), vec3(0.125, 0.062, 0.022), 0.5 * rough + 2.0 * s.y, soft);
}

// A flower: dark red in the middle, with pink petals, paler at the tips. `at` is how far out on
// a petal and how far from its middle line, in radii `r`; `which` petal.
vec3 petals(vec2 at, float r, float d, float which, vec3 base) {
	float many = texels_in(r, texel_m);
	vec2 x = at * many;
	vec2 dx = dFdx(at) * many;
	vec2 dy = dFdy(at) * many;
	float twice = exp2(float(level_at(x, dx, dy, d, coarse_m, int(max(log2(many) - 2.5, 0.0)))));
	x /= twice;
	many /= twice;
	Texel t = texel_at(x, dx / twice, dy / twice);
	ivec2 i = ivec2(floor(x)) + 4096;
	int side = 70 + int(which + 0.5);
	vec2 mid = (x + t.to_mid) / many;
	float rough = t.shown * (dice(i, side) - 0.5);
	if (which > 4.5) { // the heart, with a few yellow stamens
		return mix(vec3(0.10, 0.004, 0.010) * (1.0 + rough), vec3(0.95, 0.60, 0.10), t.shown * step(0.8, dice(i, side + 1)));
	}
	// streaks run out along the petal
	float streak = t.shown * (dice(ivec2(i.x >> 2, i.y), side + 10) - 0.5);
	float out_ = tones(1.18 * mid.x + 0.16 * streak + 0.10 * rough - 0.25 * abs(mid.y), 7.0);
	vec3 col = mix(vec3(0.14, 0.004, 0.012), vec3(0.72, 0.07, 0.28), smoothstep(0.08, 0.24, out_));
	col = mix(col, vec3(0.96, 0.30, 0.60), smoothstep(0.24, 0.42, out_));
	col = mix(col, base, smoothstep(0.48, 0.80, out_));
	// a darker fold down the middle
	float fold = (1.0 - smoothstep(0.02, 0.05, abs(mid.y))) * (1.0 - smoothstep(0.5, 0.85, mid.x));
	return col * (1.0 - 0.35 * fold) * (1.0 + 0.25 * rough);
}

// A clump of leaves, painted: the light on it falls in four tones, cool in the shade and
// warm by a fruit, and the dabs move the edges between them. No light has a gradient.
// `at` is the direction from its middle, `r` its radius.
vec3 painted(vec4 h, float d, vec4 n, vec3 base, vec3 at, float r, float open, float e) {
	float head = hyp_facing(h, n);
	Round t = round_at(at, r, d, leaf_texel_m, 2.0 * coarse_m * leaf_texel_m / texel_m);
	at = t.at;
	float px = t.px;
	// a texel is all of one tone
	e = max(e + dot(vec2(dFdx(e), dFdy(e)), t.off), 0.0);
	float leaf = t.shown * (dice(t.texel, 6 + t.side) - 0.5);

	vec3 side = pow(abs(at), vec3(8.0));
	side /= side.x + side.y + side.z;
	// no two clumps have the same dabs
	at += fract(base.g * vec3(91.7, 57.3, 33.1)) * 4.0;
	float broad = dab(at, side, 0.7, px);
	float mid = dab(at, side, 2.3, px);
	float fine = dab(at, side, 7.0, px);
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
	vdeep = UV.x;
	vkind = UV.y;
	vhalf = half_space(CUSTOM0);
	vfaces = half_space_dir(CUSTOM0, CUSTOM1.xyz);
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
	if (mat > 0.1 && mat < 0.4 && ridged < 0.999) {
		base *= mix(grain(grain_at(vhalf, vfaces, vdeep, d), int(vkind + 0.5)), vec3(1.0), ridged);
	}
	if (ridged > 0.001) {
		Bark b = bark_at(vrun, vex.x / 1.5, vex.y, vex.w, d);
		float all = max(vall, 0.0);
		float to_light = md(smooth_n, vshine) / (all + 0.05);
		// one amount of light for each texel, too
		to_light += dot(vec2(dFdx(to_light), dFdy(to_light)), b.off);
		base = mix(base, bark(b, base, vex.w, d, clamp(to_light, -1.0, 1.0), all, open, bark_flow(h)), ridged);
	} else if (mat <= 0.02) { // plates and cracks in the branch's own coordinates
		float a = vex.x;
		float t = vex.y * 6.2831853;
		float plates = sin(a * 2.1 + 2.4 * sin(t * 7.0 + a * 0.6)) * sin(t * 13.0 + 1.7 * sin(a * 1.3));
		base *= 0.8 + 0.2 * smoothstep(-0.6, 0.6, plates);
	}
	float glow = 0.0;
	bool flower = mat > 0.6 && mat < 0.67;
	bool ripe = mat > 1.1;
	bool fruit = ripe || (mat >= 0.67 && mat < 0.75);
	if (flower) {
		// petals are thin: light comes through
		float facing = md(n, vshine);
		n = facing < 0.0 ? -n : n;
		base = petals(vex.xy, vex.w, d, vrun, base);
	} else if (fruit) {
		float size = ripe ? texel_m : leaf_texel_m;
		Round t = round_at(vec3(vex.x, vex.y, vex.w), vsize, d, size, (ripe ? 1.0 : 2.0) * coarse_m * size / texel_m);
		base = ripe ? ripe_skin(t, base, vsize * 977.0) : unripe_skin(t, base, vsize * 977.0);
		// hotter in the middle, in steps of whole texels
		glow = max(hyp_facing(h, n), 0.0);
		glow = clamp(glow + dot(vec2(dFdx(glow), dFdy(glow)), t.off), 0.0, 1.0);
		glow += 0.05 * t.shown * (dice(t.texel, 60 + t.side) - 0.5);
		glow = mix(glow, tones(glow, 4.0), t.shown);
	}
	float e = hyp_shine(n, vshine, vall);
	vec3 col;
	if (ripe) {
		col = base * (1.0 + 0.35 * pow(max(glow, 0.0), 1.5));
	} else if (fruit) {
		// a quarter of a ripe one's light is its own
		col = 0.45 * base + hyp_lit(h, d, n, base, 0.0, open, e);
	} else if (mat > 0.4 && mat < 0.6) {
		col = painted(h, d, n, base, vec3(vex.x, vex.y, vex.w), vsize, open, e);
	} else {
		col = hyp_lit(h, d, n, base, flower ? 0.0 : mat, open, e);
	}
	if (mat < 0.75) {
		col = hyp_ring(col, h);
	}
	ALBEDO = hyp_out(hyp_haze(col, h, d, mat > 0.75, open));
}
