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
// Tube bark nearer than this (R) is hidden: the voxel terrain there is complete.
uniform float tube_hide = 0.0;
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

void fragment() {
	vec4 h = vh * inversesqrt(max(vh.w * vh.w - dot(vh.xyz, vh.xyz), 1e-30));
	float d = log(h.w + sqrt(max(h.w * h.w - 1.0, 0.0)));
	float mat = vex.z;
	if (mat < 0.1 && d < tube_hide) {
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
	vec3 col;
	if (mat > 0.75) { // glowing spores
		col = base * (0.85 + 0.35 * max(head, 0.0));
	} else if (mat > 0.4) { // foliage: soft light
		col = base * (0.42 + 0.5 * max(sky, 0.0) + 0.18 * max(head, 0.0));
	} else if (mat > 0.1) { // voxel bark: relief is in the geometry
		col = base * (0.28 + 0.62 * max(sky, 0.0) + 0.24 * max(head, 0.0) + 0.06 * max(-sky, 0.0));
	} else { // tube bark: plates and cracks in the branch's own coordinates
		float a = vex.x;
		float t = vex.y * 6.2831853;
		float plates = sin(a * 2.1 + 2.4 * sin(t * 7.0 + a * 0.6)) * sin(t * 13.0 + 1.7 * sin(a * 1.3));
		float bark = 0.8 + 0.2 * smoothstep(-0.6, 0.6, plates);
		col = base * bark * (0.3 + 0.62 * max(sky, 0.0) + 0.22 * max(head, 0.0) + 0.06 * max(-sky, 0.0));
	}
	float f = 1.0 - exp(-d * 0.22);
	f = max(f, smoothstep(view_dist - 1.0, view_dist, d));
	ALBEDO = mix(col, fogc(normalize(h.xyz)), clamp(f, 0.0, 1.0));
}
