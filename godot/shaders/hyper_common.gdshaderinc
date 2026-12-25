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
uniform vec3 fog_color : source_color = vec3(0.66, 0.80, 0.90);
uniform vec3 glow_color : source_color = vec3(1.0, 0.98, 0.93);
uniform vec3 deep_color : source_color = vec3(0.22, 0.50, 0.80);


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
	return el > 1e-14 ? md(n, e) * inversesqrt(el) : 1.0;
}

// How much it faces the great light.
float hyp_sky(vec4 h, vec4 n) {
	vec4 sv = vec4(normalize(hyp_sky_dir), 1.0); // the light's ideal point, a null vector
	// the direction to it at h is sv + md(sv, h) h, of length -md(sv, h), and h is
	// orthogonal to n: said this way no digits are lost far from the camera
	return md(n, sv) / max(-md(sv, h), 1e-9);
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
		float lam = ll > 1e-20 ? max(md(n, l) * inversesqrt(ll), 0.0) : 1.0;
		lit += light_col[i].rgb * 1.4 * lam * falloff(dl, 6.0 / hyp_r_meters, light_col[i].w);
	}
	return lit;
}

// The color of a surface point `h` with unit normal `n`, before the haze. `kind` is a
// mesh material: above 0.75 it glows. `open` says how open to the sky the point is: 1
// outside, 0 deep in a dug cave.
vec3 hyp_lit(vec4 h, float d, vec4 n, vec3 base, float kind, float open) {
	float head = hyp_facing(h, n);
	float sky = hyp_sky(h, n);
	vec3 lit = hyp_lamps(h, d, n, head);
	if (kind > 0.75) { // glowing spores and lamps
		return base * (0.85 + 0.35 * max(head, 0.0));
	}
	return base * (open * (0.28 + 0.62 * max(sky, 0.0) + 0.16 * max(head, 0.0) + 0.06 * max(-sky, 0.0)) + lit);
}

// Fade `col` into the sky's color with distance.
vec3 hyp_haze(vec3 col, vec4 h, float d, bool glows, float open) {
	float f = 1.0 - exp(-d * 0.22);
	f = max(f, smoothstep(hyp_view_dist - 1.0, hyp_view_dist, d));
	// underground, the haze is dark too (glowing things keep the sky haze)
	vec3 fog = fogc(normalize(h.xyz)) * (glows ? 1.0 : mix(0.03, 1.0, open));
	return mix(col, fog, clamp(f, 0.0, 1.0));
}
