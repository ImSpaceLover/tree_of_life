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
float hyp_shine(vec4 n, vec4 shine, float all) {
	// a pixel whose normal is off must not outshine the fruits: the glow would show it
	all = max(all, 0.0);
	return 0.75 * clamp(md(n, shine), 0.0, all) + 0.25 * all;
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
