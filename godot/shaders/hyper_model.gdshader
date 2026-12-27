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
// So many texels are on an item from end to end.
const float ITEM_TEXELS = 24.0;

varying vec4 vh;
varying vec4 vn;
// on the item, 1 long, and how large it is (m)
varying vec3 local;
varying flat vec3 side;
varying flat float size;

void vertex() {
	local = VERTEX;
	side = NORMAL;
	size = length(MODEL_MATRIX[0].xyz);
	vec3 v = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz / hyp_r_meters;
	vec3 n = normalize(mat3(MODEL_MATRIX) * NORMAL);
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
	mat4 m = mat4(m0, m1, m2, m3);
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

void fragment() {
	vec4 h = vh * inversesqrt(max(vh.w * vh.w - dot(vh.xyz, vh.xyz), 1e-30));
	float d = hyp_dist(h);
	vec4 n = vn + md(vn, h) * h;
	n *= inversesqrt(max(md(n, n), 1e-30));
	// at an outline the color can be a little below 0 (see hyper.gdshader)
	vec3 base = albedo.rgb * max(COLOR.rgb, 0.0) * texture(albedo_tex, UV).rgb;
#if CURRENT_RENDERER == RENDERER_COMPATIBILITY
	// Forward+ has done this to every source_color
	base = pow(base, vec3(2.2));
#endif
	if (made_of >= 0) {
		base *= grain(item_grain(d), made_of);
	}
	vec4 shine = vec4(fruit_light.xyz, dot(fruit_light.xyz, h.xyz) / h.w);
	vec3 col = hyp_lit(h, d, n, base, glow ? 1.0 : 0.25, open_sky, hyp_shine(n, shine, fruit_light.w));
	ALBEDO = hyp_out(hyp_haze(col, h, d, glow, open_sky));
}
