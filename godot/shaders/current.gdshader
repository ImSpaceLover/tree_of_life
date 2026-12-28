shader_type spatial;
render_mode unshaded, cull_disabled, blend_add, depth_draw_never, shadows_disabled, fog_disabled;
// A current as Perception shows it: countless square specks that all drift one way, close
// together in the middle. The mesh holds only dice (see ui/flows.gd); where each speck is
// follows from the straight line here.

// In the camera's own hyperboloid: the place on the line nearest to you, which way it flows
// there, and two directions square to it.
uniform vec4 at;
uniform vec4 way;
uniform vec4 aside;
uniform vec4 above;
// How far along the line that place is (m), how long it is, how far it is seen, how bright.
uniform vec4 line;
// How far (m) the specks of each of three speeds have come, less where you are.
uniform vec3 come;
uniform float r_m = 2000.0;
uniform float klein_scale = 1000.0;

// Half the length (m) of the stretch that is full of specks, and of the one with few. The
// second is a whole number of times the first, as `come` begins again after its length.
const vec2 HALF_M = vec2(125.0, 1000.0);

varying flat vec3 color;

vec4 place(float s, vec2 o) {
	vec4 p = cosh(s / r_m) * at + sinh(s / r_m) * way;
	float w = max(length(o), 1e-4);
	return cosh(w / r_m) * p + sinh(w / r_m) * (aside * o.x + above * o.y) / w;
}

// `VERTEX` is how far along its stretch a speck is (0 to 1) and how far aside (m), `UV` which
// corner of it this is, and `UV2` its stretch and speed (0 to 2, and 3 more in the long one)
// and one more die.
void vertex() {
	bool few = UV2.x > 2.5;
	float half_ = few ? HALF_M.y : HALF_M.x;
	int speed = int(UV2.x + 0.5) % 3;
	float s = mod(VERTEX.x * 2.0 * half_ + come[speed] + half_, 2.0 * half_) - half_;
	// they sway a little on the way
	float run = s + line.x;
	vec2 o = VERTEX.yz + 0.35 * vec2(sin(run / 17.0 + 40.0 * UV2.y), sin(run / 23.0 + 70.0 * UV2.y));
	vec4 head = place(s, o);
	vec4 tail = place(s - 0.16, o);
	vec4 a = PROJECTION_MATRIX * vec4(head.xyz * klein_scale, head.w);
	vec4 b = PROJECTION_MATRIX * vec4(tail.xyz * klein_scale, tail.w);
	float d = length(head.xyz) * r_m;
	float size = mix(0.04, 0.11, UV2.y * UV2.y) * abs(PROJECTION_MATRIX[1][1]) * 0.5 * VIEWPORT_SIZE.y / d;
	float drawn = clamp(size, 1.5, 9.0);
	vec2 px = 0.5 * VIEWPORT_SIZE;
	vec2 along = (a.xy / a.w - b.xy / b.w) * px;
	float long_ = length(along);
	along = long_ > 0.01 ? along / long_ : vec2(0.0, 1.0);
	// one that passes right by the eye would be a beam
	long_ = clamp(long_, drawn, 3.0 * drawn);
	vec2 mid = a.xy / a.w * px + along * (UV.y * long_ - drawn) + vec2(-along.y, along.x) * (UV.x - 0.5) * drawn;

	float light = line.w * (1.0 - smoothstep(0.7, 1.0, abs(s) / min(half_, line.z))) * smoothstep(1.0, 3.5, d);
	// what is smaller than a pixel is fainter, but adds up to a bright line
	light *= mix(0.35, 1.0, min(size / 1.5, 1.0));
	// one in eight is much brighter
	color = light * (UV2.y > 0.875 ? vec3(0.75, 1.0, 0.90) : mix(vec3(0.05, 0.42, 0.40), vec3(0.20, 0.85, 0.70), UV2.y));
	bool gone = run < 0.0 || run > line.y || abs(s) > line.z || a.w < 0.3 || b.w < 0.3 || light < 0.01;
	POSITION = gone ? vec4(2.0, 2.0, 2.0, 1.0) : vec4(mid / px * a.w, a.zw);
}

void fragment() {
	ALBEDO = color;
}
