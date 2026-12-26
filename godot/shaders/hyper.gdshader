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
// Voxel level of detail keeps the voxel size at d below about d / 40, so a branch
// thicker than 2.5 voxels (radius > d * tube_res) is drawn faithfully by voxels.
uniform float tube_res = 0.0625;
// The light of the fruits on what moves (the avatar), in camera space: see shine_on() in
// core/src/world/lights.rs. What stands still has it in its vertices.
uniform vec4 moving_light = vec4(0.0);
// Brush outline: the ball the next dig scoop takes (camera coordinates, radius in R;
// radius 0 hides it), and whether the fill button is held (changes its color).
global uniform vec4 hyp_brush;
global uniform float hyp_brush_r;
global uniform float hyp_brush_fill;

varying vec4 vh;
varying vec4 vn;
varying vec4 vex;
varying vec4 vcol;
varying vec4 vshine;
varying float vall;

// Distance between two nearby hyperboloid points without the precision loss of
// acosh(-<a,b>) in 32-bit floats: from the chord, with w - 1 = |xyz|² / (w + 1).
float hdist_near(vec4 a, vec4 b) {
	vec3 dx = a.xyz - b.xyz;
	float dw = dot(a.xyz, a.xyz) / (a.w + 1.0) - dot(b.xyz, b.xyz) / (b.w + 1.0);
	float chord = sqrt(max(dot(dx, dx) - dw * dw, 0.0));
	return 2.0 * asinh(0.5 * chord);
}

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

// How light ridged bark is, `a` along the branch and `t` around it, where the branch has
// radius `r`, seen from `d` away: the same as light() in bark.rs, but for ridges too narrow
// for the screen.
const vec4 RIDGES = vec4(10.0, 34.0, 118.0, 410.0);
const vec4 DARK = vec4(0.25, 0.4, 0.45, 0.45);

float bark_ridges(float a, float t, float r, float d) {
	float light = 1.0;
	float turn = 0.0;
	for (int i = 0; i < 4; i++) {
		float n = RIDGES[i];
		float wide = 6.2831853 * r / n;
		float shown = clamp((wide - 0.0015) / 0.0025, 0.0, 1.0) * clamp(wide / max(d, 1e-6) * 300.0 - 0.6, 0.0, 1.0);
		float lean = a * n / 13.0;
		float w = 0.9 * sin(0.7 * lean + 3.0 * sin(t) + float(i));
		float x = 0.5 * n * t + turn;
		float one = abs(sin(x + lean + w));
		float two = abs(sin(x - 0.8 * lean + 1.3 * w + 1.0));
		float crack = pow(max(1.0 - min(one, two), 0.0), 5.0);
		light *= 1.0 - DARK[i] * mix(0.187, crack, shown);
		turn += 0.6 * one;
	}
	return 0.45 + 0.75 * light;
}

// What grows on ridged bark, the same as patches() in bark.rs: high where there is moss, low
// where there is lichen.
const float PATCHES[5] = float[5](3.0, 11.0, 37.0, 129.0, 451.0);
const float HIGH[5] = float[5](0.45, 0.4, 0.35, 0.35, 0.35);

float bark_patches(float a, float t, float r, float d) {
	float sum = 0.0;
	for (int i = 0; i < 5; i++) {
		float n = PATCHES[i];
		float wide = 6.2831853 * r / n;
		float shown = clamp((wide - 0.0012) / 0.0008, 0.0, 1.0) * clamp(wide / max(d, 1e-6) * 100.0 - 0.6, 0.0, 1.0);
		float l = a * n;
		float one = sin(n * t + 1.9 * sin(0.35 * l + float(i)));
		float two = sin(0.6 * l + 1.7 * sin(floor(0.5 * n) * t + 2.0 * float(i)));
		sum += HIGH[i] * shown * one * two;
	}
	return sum;
}

// Bark of the color `base` with moss where little light falls on it, and lichen where a
// fruit shines on it. `to_light` is 1 where it faces the light and -1 on the far side.
vec3 grown(vec3 base, float light, float patches, float to_light, float all) {
	float dark = 0.5 - 0.5 * to_light;
	float moss = smoothstep(0.0, 0.12, patches + 0.9 * dark - 0.75);
	float lichen = smoothstep(0.0, 0.08, 0.7 * (1.0 - dark) - patches - 0.93) * smoothstep(0.03, 0.2, all);
	// cracks in the bark stay dark under both
	base = mix(base, vec3(0.06, 0.17, 0.025) * light, 0.85 * moss);
	return mix(base, vec3(0.30, 0.36, 0.22) * light, 0.75 * lichen);
}

// A clump of leaves, painted: the light on it falls in four tones, cool in the shade and
// warm by a fruit, and the dabs move the edges between them. No light has a gradient.
vec3 painted(vec4 h, float d, vec4 n, vec3 base, vec3 at, float open, float e) {
	at = normalize(at);
	float px = length(fwidth(at));
	vec3 side = pow(abs(at), vec3(8.0));
	side /= side.x + side.y + side.z;
	// no two clumps have the same dabs
	at += fract(base.g * vec3(91.7, 57.3, 33.1)) * 4.0;
	float broad = dab(at, side, 0.7, px);
	float mid = dab(at, side, 2.3, px);
	float fine = dab(at, side, 7.0, px);
	float head = hyp_facing(h, n);
	// The outline is ragged and round, however few triangles the ball has. Close to it
	// you look along its surface, so there less is cut off.
	float rim = (0.26 + 0.35 * mid + 0.35 * fine) * smoothstep(0.0, 0.25, d);
	float small = 0.6 * dab(at, side, 22.0, px) + 0.4 * dab(at, side, 70.0, px);
	// however near a fruit is, only single dabs get the brightest tone
	float l = min(1.5 * sqrt(e) - 0.5, 0.55) + 0.6 * broad + 0.6 * mid + 0.5 * fine + 0.5 * small;
	float soft = 0.02 + 0.7 * fwidth(l);
	vec3 col = mix(base, vec3(0.01, 0.06, 0.17), 0.7);
	col = mix(col, base, smoothstep(-soft, soft, l + 0.20));
	col = mix(col, mix(base, vec3(0.50, 0.66, 0.10), 0.6), smoothstep(-soft, soft, l - 0.26));
	col = mix(col, mix(base, vec3(1.0, 0.90, 0.32), 0.85), smoothstep(-soft, soft, l - 0.92));
	// single strokes show within a tone, too
	col *= 1.0 + 0.22 * mid + 0.30 * fine + 0.35 * small;
	// From outside, what faces away is only a sliver beyond the rim. You can be inside a
	// near one.
	if ((d < 0.25 ? abs(head) : head) < rim) {
		discard;
	}
	return col * open * (0.13 + 1.08 * smoothstep(0.0, 0.5, e)) + mix(base, col, 0.5) * hyp_lamps(h, d, n, head);
}

void vertex() {
	mat4 chart = mat4(c0, c1, c2, c3);
	vh = hyp_view_m * (chart * CUSTOM0);
	vn = hyp_view_m * (chart * CUSTOM1);
	vex = CUSTOM2;
	vcol = COLOR;
	// a tangent vector's last number follows from the others (see shine.rs)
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
	if (mat < 0.1 && d < hyp_tube_hide && vex.w > d * tube_res) {
		discard;
	}
	vec4 n = vn + md(vn, h) * h;
	n *= inversesqrt(max(md(n, n), 1e-30));
	vec4 smooth_n = n;
	if (mat > 0.1 && mat < 0.4) {
		// voxel terrain is shaded flat, a facet per triangle: the face normal is the
		// tangent direction Minkowski-orthogonal to the point and its screen-space
		// derivatives (both tangent to the flat Klein triangle)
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
			n = md(f, n) < 0.0 ? -f : f;
		}
	}
	// At an outline a pixel's middle can lie outside the triangle, and its color below 0:
	// pow() makes that no number at all, and the glow a white blob.
	vec3 base = pow(max(vcol.rgb, 0.0), vec3(2.2));
	// How open to the sky this point is: 1 outside, 0 deep in a dug cave.
	float open = clamp(vcol.a, 0.0, 1.0);
	// voxels bring their patches along
	float patches = vex.x;
	bool tube = mat < 0.1;
	float grows = mat > 0.1 && mat < 0.4 ? clamp(vex.y, 0.0, 1.0) : 0.0;
	if (mat > 0.02 && mat <= 0.07) {
		base *= pow(bark_ridges(vex.x / 1.5, vex.y * 6.2831853, vex.w, d), 2.2);
		patches = bark_patches(vex.x / 1.5, vex.y * 6.2831853, vex.w, d);
		grows = 1.0;
	} else if (mat <= 0.02) { // plates and cracks in the branch's own coordinates
		float a = vex.x;
		float t = vex.y * 6.2831853;
		float plates = sin(a * 2.1 + 2.4 * sin(t * 7.0 + a * 0.6)) * sin(t * 13.0 + 1.7 * sin(a * 1.3));
		base *= 0.8 + 0.2 * smoothstep(-0.6, 0.6, plates);
	}
	if (grows > 0.0) {
		float all = max(vall, 0.0);
		float to_light = clamp(md(smooth_n, vshine) / (all + 0.05), -1.0, 1.0);
		// how dark the cracks are, next to bark without any
		float light = 1.6 * dot(base, vec3(0.3, 0.5, 0.2)) / max(dot(vcol.rgb * vcol.rgb, vec3(0.3, 0.5, 0.2)), 1e-3);
		base = mix(base, grown(base, tube ? min(light, 1.5) : 1.0, patches, to_light, all), grows * open);
	}
	float e = hyp_shine(n, vshine, vall);
	vec3 col = mat > 0.4 && mat < 0.75 ? painted(h, d, n, base, vec3(vex.x, vex.y, vex.w), open, e)
		: hyp_lit(h, d, n, base, mat, open, e);
	if (hyp_brush_r > 0.0 && mat < 0.75) {
		// ring where the scoop's ball meets the surface, a faint tint inside it
		float db = hdist_near(h, hyp_brush) - hyp_brush_r;
		// about two pixels wide at any distance
		float aa = max(fwidth(db), 1e-9);
		float ring = 1.0 - smoothstep(1.0 * aa, 2.0 * aa, abs(db));
		float inside = 1.0 - smoothstep(0.0, aa, db);
		vec3 bc = mix(vec3(0.35, 0.9, 1.0), vec3(0.45, 1.0, 0.45), hyp_brush_fill);
		col = mix(col, bc, 0.85 * ring) + bc * 0.07 * inside;
	}
	ALBEDO = hyp_out(hyp_haze(col, h, d, mat > 0.75, open));
}
