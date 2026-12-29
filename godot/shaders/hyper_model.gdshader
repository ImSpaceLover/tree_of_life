// Draws an ordinary Godot mesh, authored and animated in metres, in H³.
//
// Godot poses the mesh as usual (skeletons, node transforms); what it calls world space
// is the model's flat local space, in metres. This shader wraps that space onto the
// hyperboloid around the model's anchor and takes it to the camera: m0..m3 are the
// anchor's frame in camera space, multiplied on the CPU in doubles (what is near the
// camera would lose its fine digits here), per instance, so models share materials.
// (Instance uniforms cannot be mat4, and their buffer is small: fine for models, not
// for terrain.)
shader_type spatial;
render_mode unshaded, cull_back, fog_disabled, shadows_disabled, skip_vertex_transform;
#include "res://shaders/hyper_common.gdshaderinc"

instance uniform vec4 m0 = vec4(1.0, 0.0, 0.0, 0.0);
instance uniform vec4 m1 = vec4(0.0, 1.0, 0.0, 0.0);
instance uniform vec4 m2 = vec4(0.0, 0.0, 1.0, 0.0);
instance uniform vec4 m3 = vec4(0.0, 0.0, 0.0, 1.0);
// How open to the sky the model stands: 1 outside, 0 deep in a dug cave.
instance uniform float open_sky = 1.0;
// The light of the fruits on it: direction times strength in camera space, and the sum of
// the strengths.
instance uniform vec4 fruit_light = vec4(0.0);
uniform vec4 albedo : source_color = vec4(1.0);
uniform sampler2D albedo_tex : source_color, hint_default_white, filter_nearest, repeat_enable;
uniform bool glow = false;
// false: Klein, straight edges stay straight. true: the exponential map, lengths along
// rays from the anchor stay exact; for models that span many metres.
uniform bool bend = false;
// What an item is made of (see materials.rs), or -1: it looks as that does where it was cut.
uniform int made_of = -1;
// Where the middle of its tree was, across the length of the piece (its x axis).
uniform vec2 pith = vec2(0.0);
// Where you stand (m, from the eye), w = 0: not to be seen.
global uniform vec4 hyp_body;
// A model of tools/slice: the texture is its color, the color of its vertices is what that
// comes to from afar, their alpha is 0 where it glows, and UV2.x says how far (m) it sways.
uniform bool painted = false;
// Many of them in one mesh: each has its own light, as fruit_light but in the frame of all,
// and how open to the sky it stands in the alpha of its color.
uniform bool many = false;
uniform int struck_n = 0;
uniform vec4 struck[16]; // foot in the shared frame, seconds since impact
uniform float struck_share[16];
// So many texels are on an item from end to end.
const float ITEM_TEXELS = 24.0;

varying vec4 vh;
varying vec4 vn;
// on the item, 1 long, and how large it is (m)
varying vec3 local;
varying flat vec3 side;
varying flat float size;
varying flat vec4 shone;
varying flat float open_here;

void vertex() {
	mat4 m = mat4(m0, m1, m2, m3);
	shone = many ? vec4((m * vec4(INSTANCE_CUSTOM.xyz, 0.0)).xyz, INSTANCE_CUSTOM.w) : fruit_light;
	open_here = many ? clamp(INSTANCE_CUSTOM.w < 0.0 ? 0.0 : COLOR.a * 2.0 - 1.0, 0.0, 1.0) : open_sky;
	local = VERTEX;
	side = NORMAL;
	size = length(MODEL_MATRIX[0].xyz);
	vec3 at = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	if (painted && UV2.x > 0.0) {
		// what stands near each other sways nearly alike, as in a breath of air
		vec3 root = MODEL_MATRIX[3].xyz;
		float t = TIME * 1.1 + dot(root, vec3(0.31, 0.17, 0.27));
		at += UV2.x * (normalize(MODEL_MATRIX[0].xyz) * sin(t) + normalize(MODEL_MATRIX[2].xyz) * 0.6 * sin(1.37 * t + 1.0));
	}
	vec3 n = normalize(mat3(MODEL_MATRIX) * NORMAL);
	if (many && struck_n > 0) {
		vec3 foot = MODEL_MATRIX[3].xyz;
		for (int i = 0; i < struck_n; i++) {
			if (distance(foot, struck[i].xyz) < 0.02) {
				float age = struck[i].w;
				float a = 0.22 * struck_share[i] + 0.25 * exp(-6.0 * age) * sin(38.0 * age);
				vec3 axis = normalize(cross(MODEL_MATRIX[1].xyz, MODEL_MATRIX[0].xyz));
				vec3 offset = at - foot;
				float ca = cos(a);
				float sa = sin(a);
				at = foot + ca * offset + sa * cross(axis, offset) + (1.0 - ca) * axis * dot(axis, offset);
				n = ca * n + sa * cross(axis, n) + (1.0 - ca) * axis * dot(axis, n);
				break;
			}
		}
	}
	vec3 v = at / hyp_r_meters;
	vec4 h;
	vec4 hn;
	float s = length(v);
	if (bend && s > 1e-6) {
		vec3 u = v / s;
		float along = dot(n, u);
		h = vec4(sinh(s) * u, cosh(s));
		hn = along * vec4(cosh(s) * u, sinh(s)) + vec4((n - along * u) * s / sinh(s), 0.0);
	} else {
		// a flat plane n·x = c is a geodesic plane with the normal (n, c)
		h = vec4(v, 1.0) * inversesqrt(max(1.0 - s * s, 1e-6));
		hn = vec4(n, dot(n, v));
	}
	vh = m * h;
	vn = m * hn;
	POSITION = PROJECTION_MATRIX * vec4(vh.xyz * klein_scale, vh.w);
}

// Items are drawn like the ground they are from, a lump as if it were some metres wide.
Grain item_grain(float d) {
	vec3 n = abs(side);
	Grain g;
	g.side = n.x > n.y ? (n.x > n.z ? 0 : 2) : (n.y > n.z ? 1 : 2);
	vec3 x = local * ITEM_TEXELS;
	vec3 ax = dFdx(x);
	vec3 ay = dFdy(x);
	vec2 q = across(x, g.side);
	vec2 dx = across(ax, g.side);
	vec2 dy = across(ay, g.side);
	float from = coarse_m * size / (ITEM_TEXELS * texel_m);
	float big = exp2(float(level_at(q, dx, dy, d, from, 3)));
	Texel t = texel_at(q / big, dx / big, dy / big);
	g.texel = ivec2(floor(q / big));
	g.shown = t.shown;
	g.at = (x + ax * t.off.x + ay * t.off.y) * texel_m;
	g.deep = length(g.at.yz - pith * ITEM_TEXELS * texel_m);
	g.px = max(length(abs(ax) + abs(ay)), 0.9 * big * t.shown) * texel_m;
	return g;
}

// Whether something is between the eye and you: a hole in it shows you, in coarse dots that
// thin out toward its rim.
bool in_the_way(vec4 h, vec2 at) {
	const float DOTS[16] = {0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0};
	vec3 p = h.xyz / h.w * hyp_r_meters;
	float far = dot(hyp_body.xyz, hyp_body.xyz);
	float t = dot(p, hyp_body.xyz) / max(far, 1e-3);
	if (hyp_body.w < 0.5 || far < 1.0 || t > 0.82) {
		return false;
	}
	float shown = smoothstep(0.45, 1.0, length(p - hyp_body.xyz * max(t, 0.0)) / (0.35 + 0.9 * max(t, 0.0)));
	ivec2 dot_at = ivec2(at / 3.0) % 4;
	return shown * 16.0 <= DOTS[dot_at.y * 4 + dot_at.x] + 0.5;
}

void fragment() {
	vec4 h = vh * inversesqrt(max(vh.w * vh.w - dot(vh.xyz, vh.xyz), 1e-30));
	if (painted && in_the_way(h, FRAGCOORD.xy)) {
		discard;
	}
	float d = hyp_dist(h);
	vec4 n = vn + md(vn, h) * h;
	n *= inversesqrt(max(md(n, n), 1e-30));
	vec3 base;
	bool glows = glow;
	if (painted) {
		glows = COLOR.a < 0.25;
		vec2 x = UV * vec2(textureSize(albedo_tex, 0));
		vec2 foot = fwidth(x);
		// texels that got too small to see give way to the color of the whole face
		float shown = 1.0 - smoothstep(0.8, 1.6, max(foot.x, foot.y));
		vec4 texel = textureLod(albedo_tex, UV, 0.0);
		// leaves and fringes are cut out in whole texels
		if (texel.a < 0.5) {
			discard;
		}
		vec3 near = texel.rgb;
#if CURRENT_RENDERER == RENDERER_COMPATIBILITY
		base = mix(pow(max(COLOR.rgb, 0.0), vec3(1.0 / 2.2)), near, shown);
#else
		base = hyp_in(mix(max(COLOR.rgb, 0.0), near, shown));
#endif
	} else {
		// at an outline the color can be a little below 0 (see hyper.gdshader)
		base = albedo.rgb * max(COLOR.rgb, 0.0) * texture(albedo_tex, UV).rgb;
#if CURRENT_RENDERER == RENDERER_COMPATIBILITY
		// Forward+ has done this to every source_color
		base = pow(base, vec3(2.2));
#endif
	}
	if (made_of >= 0) {
		base *= grain(item_grain(d), made_of);
	}
	vec4 shine = vec4(shone.xyz, dot(shone.xyz, h.xyz) / h.w);
	float kind = painted ? 0.25 : (glows ? 1.0 : 0.25);
	vec3 col = hyp_lit(h, d, n, base, kind, open_here, hyp_shine(n, shine, shone.w));
	if (painted && glows) {
		col = base * (1.0 + 0.35 * max(hyp_facing(h, n), 0.0));
	}
	ALBEDO = hyp_out(hyp_haze(col, h, d, glows, open_here));
}
