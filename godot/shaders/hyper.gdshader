// Hyperbolic world shader.
//
// Vertices carry hyperboloid positions (CUSTOM0) and 4D normals (CUSTOM1) in the
// chart of some cell. Each cell's material carries that chart -> player-chart matrix
// as four uniforms (c0..c3); all meshes of a cell share it. Per-instance uniforms
// would be simpler, but Godot keeps those in one fixed-size buffer that thousands of
// meshes overflow, and meshes past the limit then draw in the wrong place. What
// changes every frame (camera, lights) is in global uniforms, set once per frame.
// `hyp_view_m` takes the player chart to the camera.
// The Klein model is the perspective divide by W, so geodesic triangles rasterize
// normally: clip position = projection * (xyz * klein_scale, w).
shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled, shadows_disabled, skip_vertex_transform;

uniform vec4 c0;
uniform vec4 c1;
uniform vec4 c2;
uniform vec4 c3;
global uniform mat4 hyp_view_m;
global uniform vec3 hyp_sky_dir;
uniform float klein_scale = 1000.0;
global uniform float hyp_view_dist;
// Tube bark nearer than this (R) is hidden where the voxel terrain is complete and
// fine enough to draw the branch (see the fragment shader).
global uniform float hyp_tube_hide;
// Voxel level of detail keeps the voxel size at d below about d / 40, so a branch
// thicker than 2.5 voxels (radius > d * tube_res) is drawn faithfully by voxels.
uniform float tube_res = 0.0625;
// Lights. Positions are camera-space hyperboloid points; light_col is rgb + range (R).
global uniform int hyp_light_count;
// Brush outline: the ball the next dig scoop takes (camera coordinates, radius in R;
// radius 0 hides it), and whether the fill button is held (changes its color).
global uniform vec4 hyp_brush;
global uniform float hyp_brush_r;
global uniform float hyp_brush_fill;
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
uniform vec3 fog_color : source_color = vec3(0.66, 0.80, 0.90);
uniform vec3 glow_color : source_color = vec3(1.0, 0.98, 0.93);
uniform vec3 deep_color : source_color = vec3(0.22, 0.50, 0.80);

varying vec4 vh;
varying vec4 vn;
varying vec4 vex;
varying vec4 vcol;

float md(vec4 a, vec4 b) { return dot(a.xyz, b.xyz) - a.w * b.w; }
// Distance between two nearby hyperboloid points without the precision loss of
// acosh(-<a,b>) in 32-bit floats: from the chord, with w - 1 = |xyz|² / (w + 1).
float hdist_near(vec4 a, vec4 b) {
	vec3 dx = a.xyz - b.xyz;
	float dw = dot(a.xyz, a.xyz) / (a.w + 1.0) - dot(b.xyz, b.xyz) / (b.w + 1.0);
	float chord = sqrt(max(dot(dx, dx) - dw * dw, 0.0));
	return 2.0 * asinh(0.5 * chord);
}

vec3 fogc(vec3 dir) {
	float g = dot(dir, normalize(hyp_sky_dir));
	vec3 c = mix(fog_color, deep_color, 0.55 * max(-g, 0.0));
	return mix(c, glow_color, pow(max(g, 0.0), 6.0) * 0.8 + 0.08 * max(g, 0.0));
}

void vertex() {
	mat4 chart = mat4(c0, c1, c2, c3);
	vh = hyp_view_m * (chart * CUSTOM0);
	vn = hyp_view_m * (chart * CUSTOM1);
	vex = CUSTOM2;
	vcol = COLOR;
	POSITION = PROJECTION_MATRIX * vec4(vh.xyz * klein_scale, vh.w);
}

// Falloff of a light at distance d (R): H³'s inverse square (a sphere's area grows
// like sinh² d), softened near the light, with a smooth cutoff at its range.
float falloff(float d, float s0, float range) {
	float x = sinh(d) / s0;
	return (1.0 - smoothstep(0.6 * range, range, d)) / (1.0 + x * x);
}

void fragment() {
	vec4 h = vh * inversesqrt(max(vh.w * vh.w - dot(vh.xyz, vh.xyz), 1e-30));
	float d = log(h.w + sqrt(max(h.w * h.w - 1.0, 0.0)));
	float mat = vex.z;
	// Thinner branches keep their tube as well: it sits just inside the voxel surface,
	// so it only shows where coarse voxels are too blocky to draw the branch whole.
	if (mat < 0.1 && d < hyp_tube_hide && vex.w > d * tube_res) {
		discard;
	}
	vec4 n = vn + md(vn, h) * h;
	n *= inversesqrt(max(md(n, n), 1e-30));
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
	vec4 e = vec4(0.0, 0.0, 0.0, 1.0) - h.w * h;
	float el = md(e, e);
	float head = el > 1e-14 ? md(n, e) * inversesqrt(el) : 1.0;
	vec4 sv = vec4(normalize(hyp_sky_dir), 1.0); // the light's ideal point, a null vector
	vec4 s = sv + md(sv, h) * h;
	float sl = md(s, s);
	float sky = sl > 1e-14 ? md(n, s) * inversesqrt(sl) : 0.0;
	vec3 base = pow(vcol.rgb, vec3(2.2));
	// How open to the sky this point is: 1 outside, 0 deep in a dug cave.
	float open = vcol.a;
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
		float lam = ll > 1e-20 ? max(md(n, l) * inversesqrt(ll), 0.0) : 1.0;
		lit += light_col[i].rgb * 1.4 * lam * falloff(dl, 6.0 / hyp_r_meters, light_col[i].w);
	}
	vec3 col;
	if (mat > 0.75) { // glowing spores and lamps
		col = base * (0.85 + 0.35 * max(head, 0.0));
	} else if (mat > 0.4) { // foliage: soft light
		col = base * (open * (0.42 + 0.5 * max(sky, 0.0) + 0.12 * max(head, 0.0)) + lit);
	} else if (mat > 0.1) { // voxel bark: relief is in the geometry; lit like the tubes
		col = base * (open * (0.28 + 0.62 * max(sky, 0.0) + 0.16 * max(head, 0.0) + 0.06 * max(-sky, 0.0)) + lit);
	} else { // tube bark: plates and cracks in the branch's own coordinates
		float a = vex.x;
		float t = vex.y * 6.2831853;
		float plates = sin(a * 2.1 + 2.4 * sin(t * 7.0 + a * 0.6)) * sin(t * 13.0 + 1.7 * sin(a * 1.3));
		float bark = 0.8 + 0.2 * smoothstep(-0.6, 0.6, plates);
		col = base * bark * (open * (0.28 + 0.62 * max(sky, 0.0) + 0.16 * max(head, 0.0) + 0.06 * max(-sky, 0.0)) + lit);
	}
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
	float f = 1.0 - exp(-d * 0.22);
	f = max(f, smoothstep(hyp_view_dist - 1.0, hyp_view_dist, d));
	// underground, the haze is dark too (glowing things keep the sky haze)
	vec3 fog = fogc(normalize(h.xyz)) * (mat > 0.75 ? 1.0 : mix(0.03, 1.0, open));
	ALBEDO = mix(col, fog, clamp(f, 0.0, 1.0));
}
