// Hyperbolic world shader.
//
// Vertices carry hyperboloid positions (CUSTOM0) and 4D normals (CUSTOM1) in the
// chart of some cell. Each instance carries that chart -> player-chart matrix as
// four instance uniforms (c0..c3); `view_m` takes the player chart to the camera.
// The Klein model is the perspective divide by W, so geodesic triangles rasterize
// normally: clip position = projection * (xyz * klein_scale, w).
shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled, shadows_disabled, skip_vertex_transform;

instance uniform vec4 c0;
instance uniform vec4 c1;
instance uniform vec4 c2;
instance uniform vec4 c3;
uniform mat4 view_m;
uniform vec3 sky_dir = vec3(0.0, 1.0, 0.0);
uniform float klein_scale = 1000.0;
uniform float view_dist = 4.0;
// Tube bark nearer than this (R) is hidden where the voxel terrain is complete and
// fine enough to draw the branch (see the fragment shader).
uniform float tube_hide = 0.0;
// Voxel level of detail keeps the voxel size at d below about d / 40, so a branch
// thicker than 2.5 voxels (radius > d * tube_res) is drawn faithfully by voxels.
uniform float tube_res = 0.0625;
// Lights. Positions are camera-space hyperboloid points; light_col is rgb + range (R).
uniform int light_count = 0;
uniform vec4 light_pos[15];
uniform vec4 light_col[15];
uniform float headlamp = 0.0;
// Meters in one R, for light falloff distances.
uniform float r_meters = 1000.0;
uniform vec3 fog_color : source_color = vec3(0.66, 0.80, 0.90);
uniform vec3 glow_color : source_color = vec3(1.0, 0.98, 0.93);
uniform vec3 deep_color : source_color = vec3(0.22, 0.50, 0.80);

varying vec4 vh;
varying vec4 vn;
varying vec4 vex;
varying vec4 vcol;

float md(vec4 a, vec4 b) { return dot(a.xyz, b.xyz) - a.w * b.w; }

vec3 fogc(vec3 dir) {
	float g = dot(dir, normalize(sky_dir));
	vec3 c = mix(fog_color, deep_color, 0.55 * max(-g, 0.0));
	return mix(c, glow_color, pow(max(g, 0.0), 6.0) * 0.8 + 0.08 * max(g, 0.0));
}

void vertex() {
	mat4 chart = mat4(c0, c1, c2, c3);
	vh = view_m * (chart * CUSTOM0);
	vn = view_m * (chart * CUSTOM1);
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
	if (mat < 0.1 && d < tube_hide && vex.w > d * tube_res) {
		discard;
	}
	vec4 n = vn + md(vn, h) * h;
	n *= inversesqrt(max(md(n, n), 1e-30));
	vec4 e = vec4(0.0, 0.0, 0.0, 1.0) - h.w * h;
	float el = md(e, e);
	float head = el > 1e-14 ? md(n, e) * inversesqrt(el) : 1.0;
	vec4 sv = vec4(normalize(sky_dir), 1.0); // the light's ideal point, a null vector
	vec4 s = sv + md(sv, h) * h;
	float sl = md(s, s);
	float sky = sl > 1e-14 ? md(n, s) * inversesqrt(sl) : 0.0;
	vec3 base = pow(vcol.rgb, vec3(2.2));
	// How open to the sky this point is: 1 outside, 0 deep in a dug cave.
	float open = vcol.a;
	// Headlamp: a spotlight from the camera along -Z.
	vec3 lit = vec3(0.0);
	if (headlamp > 0.0) {
		float cone = smoothstep(0.83, 0.93, dot(normalize(h.xyz), vec3(0.0, 0.0, -1.0)));
		lit += vec3(1.0, 0.95, 0.85) * 1.6 * headlamp * cone * max(head, 0.0) * falloff(d, 10.0 / r_meters, 80.0 / r_meters);
	}
	for (int i = 0; i < light_count; i++) {
		vec4 L = light_pos[i];
		float dl = acosh(max(-md(h, L), 1.0));
		vec4 l = L + md(L, h) * h;
		float ll = md(l, l);
		float lam = ll > 1e-20 ? max(md(n, l) * inversesqrt(ll), 0.0) : 1.0;
		lit += light_col[i].rgb * 1.4 * lam * falloff(dl, 6.0 / r_meters, light_col[i].w);
	}
	vec3 col;
	if (mat > 0.75) { // glowing spores and lamps
		col = base * (0.85 + 0.35 * max(head, 0.0));
	} else if (mat > 0.4) { // foliage: soft light
		col = base * (open * (0.42 + 0.5 * max(sky, 0.0) + 0.12 * max(head, 0.0)) + lit);
	} else if (mat > 0.1) { // voxel bark: relief is in the geometry
		col = base * (open * (0.26 + 0.62 * max(sky, 0.0) + 0.16 * max(head, 0.0) + 0.06 * max(-sky, 0.0)) + 0.01 + lit);
	} else { // tube bark: plates and cracks in the branch's own coordinates
		float a = vex.x;
		float t = vex.y * 6.2831853;
		float plates = sin(a * 2.1 + 2.4 * sin(t * 7.0 + a * 0.6)) * sin(t * 13.0 + 1.7 * sin(a * 1.3));
		float bark = 0.8 + 0.2 * smoothstep(-0.6, 0.6, plates);
		col = base * bark * (open * (0.28 + 0.62 * max(sky, 0.0) + 0.16 * max(head, 0.0) + 0.06 * max(-sky, 0.0)) + lit);
	}
	float f = 1.0 - exp(-d * 0.22);
	f = max(f, smoothstep(view_dist - 1.0, view_dist, d));
	// underground, the haze is dark too (glowing things keep the sky haze)
	vec3 fog = fogc(normalize(h.xyz)) * (mat > 0.75 ? 1.0 : mix(0.03, 1.0, open));
	ALBEDO = mix(col, fog, clamp(f, 0.0, 1.0));
}
