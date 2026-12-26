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
uniform sampler2D albedo_tex : source_color, hint_default_white;
uniform bool glow = false;
// false: Klein, straight edges stay straight. true: the exponential map, lengths along
// rays from the anchor stay exact; for models that span many metres.
uniform bool bend = false;

varying vec4 vh;
varying vec4 vn;

void vertex() {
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
	vec4 shine = vec4(fruit_light.xyz, dot(fruit_light.xyz, h.xyz) / h.w);
	vec3 col = hyp_lit(h, d, n, base, glow ? 1.0 : 0.25, open_sky, hyp_shine(n, shine, fruit_light.w));
	ALBEDO = hyp_out(hyp_haze(col, h, d, glow, open_sky));
}
