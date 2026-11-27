// Background: haze brightening toward the light's ideal point. Must match fogc()
// in hyper.gdshader so distant geometry fades into it seamlessly. The camera sits
// at the origin with identity rotation, so EYEDIR is the camera-space direction.
shader_type sky;

uniform vec3 sky_dir = vec3(0.0, 1.0, 0.0);
uniform vec3 fog_color : source_color = vec3(0.66, 0.80, 0.90);
uniform vec3 glow_color : source_color = vec3(1.0, 0.98, 0.93);
uniform vec3 deep_color : source_color = vec3(0.22, 0.50, 0.80);

void sky() {
	float g = dot(EYEDIR, normalize(sky_dir));
	vec3 c = mix(fog_color, deep_color, 0.55 * max(-g, 0.0));
	COLOR = mix(c, glow_color, pow(max(g, 0.0), 6.0) * 0.8 + 0.08 * max(g, 0.0));
}
