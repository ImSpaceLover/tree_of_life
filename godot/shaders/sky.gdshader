// Background: haze brightening toward the light's ideal point. Must match fogc()
// in hyper.gdshader so distant geometry fades into it seamlessly. The camera sits
// at the origin with identity rotation, so EYEDIR is the camera-space direction.
shader_type sky;

uniform vec3 sky_dir = vec3(0.0, 1.0, 0.0);
uniform vec3 fog_color = vec3(0.085, 0.13, 0.21);
uniform vec3 glow_color = vec3(0.14, 0.18, 0.26);
uniform vec3 deep_color = vec3(0.045, 0.07, 0.15);

// The same as in hyper_common.gdshaderinc, which a sky can't include.
vec3 hyp_out(vec3 c) {
#if CURRENT_RENDERER == RENDERER_COMPATIBILITY
	return c;
#else
	return mix(c / 12.92, pow((c + 0.055) / 1.055, vec3(2.4)), step(0.04045, c));
#endif
}

void sky() {
	float g = dot(EYEDIR, normalize(sky_dir));
	vec3 c = mix(fog_color, deep_color, 0.55 * max(-g, 0.0));
	c = mix(c, glow_color, pow(max(g, 0.0), 6.0) * 0.8 + 0.08 * max(g, 0.0));
	COLOR = hyp_out(c);
}
