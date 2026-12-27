// What you see through: resin, where it meets the air (see mesh_node in voxel.rs). The
// wood behind it is there already, in the picture that is drawn so far: this tints it by
// the way the light has gone through the resin, pale gold where that is short and deep
// amber where it is long. If ever there is nothing behind it, that is a very long way.
shader_type spatial;
render_mode unshaded, cull_disabled, fog_disabled, shadows_disabled, skip_vertex_transform, depth_draw_always;
#include "res://shaders/hyper_common.gdshaderinc"

uniform vec4 c0;
uniform vec4 c1;
uniform vec4 c2;
uniform vec4 c3;
uniform sampler2D picture : hint_screen_texture, repeat_disable, filter_nearest;
uniform sampler2D depths : hint_depth_texture, repeat_disable, filter_nearest;
// How much of red, green and blue a metre of it takes.
uniform vec3 takes = vec3(0.07, 0.26, 0.95);
// How bright it is itself, next to a wall in the same light.
uniform vec3 body = vec3(0.80, 0.33, 0.03);

varying vec4 vh;
varying vec4 vn;
varying vec4 vshine;
varying float vall;
varying float vopen;
varying vec3 vhalf;
varying vec3 vfaces;

void vertex() {
	mat4 chart = mat4(c0, c1, c2, c3);
	vh = hyp_view_m * (chart * CUSTOM0);
	// a tangent vector's last number follows from the others (see shine.rs)
	vn = hyp_view_m * (chart * vec4(CUSTOM1.xyz, dot(CUSTOM1.xyz, CUSTOM0.xyz) / CUSTOM0.w));
	vshine = hyp_view_m * (chart * vec4(CUSTOM3.xyz, dot(CUSTOM3.xyz, CUSTOM0.xyz) / CUSTOM0.w));
	vall = CUSTOM3.w;
	vopen = COLOR.a;
	vhalf = half_space(CUSTOM0);
	vfaces = half_space_dir(CUSTOM0, CUSTOM1.xyz);
	POSITION = PROJECTION_MATRIX * vec4(vh.xyz * klein_scale, vh.w);
}

// How far (R) from the camera what is drawn at `uv` is.
float far_at(vec2 uv, mat4 unproject) {
	float z = textureLod(depths, uv, 0.0).r;
#if CURRENT_RENDERER == RENDERER_COMPATIBILITY
	z = 2.0 * z - 1.0;
#endif
	vec4 q = unproject * vec4(2.0 * uv - 1.0, z, 1.0);
	// in the Klein model a point at distance d is tanh d from the middle
	return atanh(min(length(q.xyz / q.w) / klein_scale, 0.9999));
}

void fragment() {
	vec4 h = vh * inversesqrt(max(vh.w * vh.w - dot(vh.xyz, vh.xyz), 1e-30));
	float d = hyp_dist(h);
	vec4 n = vn + md(vn, h) * h;
	n *= inversesqrt(max(md(n, n), 1e-30));
	vec4 facet = hyp_flat(h, vh, n);
	float open = clamp(vopen, 0.0, 1.0);
	float through = max(far_at(SCREEN_UV, INV_PROJECTION_MATRIX) - d, 0.0) * hyp_r_meters;
	// clouds in it take more of the light, and bubbles shine
	vec3 clouds = grain(grain_at(vhalf, vfaces, 0.0, d), 3);
	vec3 left = exp(-through * takes * mix(vec3(1.0), 1.0 / max(clouds, 0.3), 0.8));
	vec3 behind = hyp_in(textureLod(picture, SCREEN_UV, 0.0).rgb);
	float e = hyp_shine(facet, vshine, vall);
	vec3 own = hyp_lit(h, d, facet, body * clouds, 0.25, open, e) * (1.0 - left);
	// it is smooth: the sky at its rim, and the fruits in it
	// where it runs out on the wood there is nothing left to shine
	float shines = smoothstep(0.0, 0.4, through);
	float head = clamp(abs(hyp_facing(h, n)), 0.0, 1.0);
	own += shines * fogc(normalize(h.xyz)) * open * 0.8 * pow(1.0 - head, 4.0);
	vec4 eye = vec4(0.0, 0.0, 0.0, 1.0) - h.w * h;
	eye *= inversesqrt(max(md(eye, eye), 1e-20));
	vec4 to_light = vshine + md(vshine, h) * h;
	to_light *= inversesqrt(max(md(to_light, to_light), 1e-20));
	vec4 mid = eye + to_light;
	mid *= inversesqrt(max(md(mid, mid), 1e-20));
	own += shines * FRUIT * 0.7 * min(max(vall, 0.0), 1.0) * pow(max(md(n, mid), 0.0), 80.0);
	vec3 col = behind * left + hyp_haze(own, h, d, false, open);
	ALBEDO = hyp_out(hyp_ring(col, h));
}
