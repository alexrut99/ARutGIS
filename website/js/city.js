// Central Bangkok in 3D: 4.4 × 4.4 km of real buildings under the sun of the hour chosen, with
// their shadows, their windows lit after dark, and the bridges over the river. Loaded only when the
// page comes near it, and drawn only when something changes. How the data was made: ../img/3d/README.md.
import { context, program, image, texture, small, calm } from "./gl.js";
import { LAMPS } from "./spans.js";

// The square, in metres of WGS 84 / UTM zone 47N. Positions in city.bin are decimetres from its
// north-west corner, x to the east and y to the south.
const SIDE = 4400, UNIT = SIDE * 10;
const LAT = 13.74, LON = 100.51;
// The parts of the city to look at; two of them share their data. `flight` goes on from `home`, once round and back.
const SCENES = {
  sathon: {
    file: "city", west: 662782, south: 1515856, bridges: () => import("./bridge.js"),
    places: [
      { name: "มหานคร", note: "314 ม.", e: 665245, n: 1517648, h: 314 },
      { name: "ไอคอนสยาม", e: 663295, n: 1518012, h: 45 },
      { name: "สเตททาวเวอร์", e: 664029, n: 1517438, h: 247 },
      { name: "สะพานตากสิน", e: 663494, n: 1517206, h: 24 },
      { name: "แม่น้ำเจ้าพระยา", e: 663568, n: 1517730, h: 0, area: true },
      { name: "สวนลุมพินี", e: 666678, n: 1518454, h: 0, area: true },
    ],
    home: { yaw: -1.2, pitch: 0.2, dist: 0.5, x: -0.14, y: 0.06 },
    // Over Taksin Bridge, about Mahanakhon, over Lumphini and back.
    flight: [
      { yaw: -0.6, pitch: 0.18, dist: 0.2, x: -0.32, y: 0.18 },
      { yaw: -0.6, pitch: 0.16, dist: 0.26, x: 0.03, y: 0.09 },
      { yaw: 0.5, pitch: 0.2, dist: 0.28, x: 0.06, y: 0.08 },
      { yaw: 1.5, pitch: 0.3, dist: 0.44, x: 0.12, y: 0.02 },
      { yaw: 2.9, pitch: 0.27, dist: 0.46, x: 0, y: 0.06 },
      { yaw: 4.1, pitch: 0.22, dist: 0.5, x: -0.1, y: 0.06 },
    ],
  },
  rama8: {
    file: "rama8", west: 659589, south: 1519818, bridges: () => import("./rama8.js"),
    places: [
      { name: "สะพานพระราม 8", note: "160 ม.", e: 661712, n: 1522763, h: 160 },
      { name: "สะพานพระปิ่นเกล้า", e: 661181, n: 1521911, h: 24 },
      { name: "สะพานกรุงธน", e: 662421, n: 1524020, h: 26 },
      { name: "พระบรมมหาราชวัง", e: 661309, n: 1520618, h: 0, area: true },
      { name: "แม่น้ำเจ้าพระยา", e: 661489, n: 1522268, h: 0, area: true },
    ],
    home: { yaw: 0.5, pitch: 0.12, dist: 0.2, x: 0, y: -0.16 },
    flight: [
      { yaw: 1.3, pitch: 0.16, dist: 0.17, x: 0, y: -0.16 },
      { yaw: 2.3, pitch: 0.2, dist: 0.24, x: 0.01, y: -0.15 },
      { yaw: 3.4, pitch: 0.2, dist: 0.24, x: 0, y: -0.14 },
      { yaw: 4.6, pitch: 0.24, dist: 0.27, x: 0, y: -0.13 },
      { yaw: 5.8, pitch: 0.18, dist: 0.27, x: 0, y: -0.13 },
    ],
  },
  bhumibol: {
    file: "bhumibol", west: 663169, south: 1509497, bridges: () => import("./bhumibol.js"),
    places: [
      { name: "ภูมิพล 1", e: 666385, n: 1511499, h: 166 },
      { name: "ภูมิพล 2", e: 666554, n: 1510527, h: 175 },
      { name: "พระราม 9", e: 663994, n: 1512935, h: 134 },
      { name: "ทศมราชัน", e: 664311, n: 1513277, h: 134 },
      { name: "แม่น้ำเจ้าพระยา", e: 665469, n: 1511747, h: 0, area: true },
      { name: "บางกะเจ้า", e: 667069, n: 1511397, h: 0, area: true },
    ],
    home: { yaw: -0.9, pitch: 0.2, dist: 0.3, x: 0.24, y: 0.11 },
    flight: [
      { yaw: 0.1, pitch: 0.2, dist: 0.32, x: 0.25, y: 0.12 },
      { yaw: 1.2, pitch: 0.24, dist: 0.34, x: 0.24, y: 0.12 },
      { yaw: 2.4, pitch: 0.2, dist: 0.3, x: 0.24, y: 0.1 },
      { yaw: 3.6, pitch: 0.26, dist: 0.34, x: 0.24, y: 0.12 },
      { yaw: 4.5, pitch: 0.22, dist: 0.34, x: 0.24, y: 0.11 },
    ],
  },
  rama9: {
    file: "bhumibol", west: 663169, south: 1509497, bridges: () => import("./bhumibol.js"),
    places: [
      { name: "พระราม 9", e: 663994, n: 1512935, h: 134 },
      { name: "ทศมราชัน", e: 664311, n: 1513277, h: 134 },
      { name: "ภูมิพล 1", e: 666385, n: 1511499, h: 166 },
      { name: "ภูมิพล 2", e: 666554, n: 1510527, h: 175 },
      { name: "แม่น้ำเจ้าพระยา", e: 665469, n: 1511747, h: 0, area: true },
      { name: "บางกะเจ้า", e: 667069, n: 1511397, h: 0, area: true },
    ],
    home: { yaw: -0.2, pitch: 0.14, dist: 0.23, x: -0.27, y: -0.315 },
    flight: [
      { yaw: 0.9, pitch: 0.16, dist: 0.2, x: -0.276, y: -0.32 },
      { yaw: 2.0, pitch: 0.16, dist: 0.22, x: -0.276, y: -0.32 },
      { yaw: 3.1, pitch: 0.2, dist: 0.24, x: -0.27, y: -0.31 },
      { yaw: 4.1, pitch: 0.18, dist: 0.24, x: -0.27, y: -0.31 },
      { yaw: 5.1, pitch: 0.15, dist: 0.24, x: -0.27, y: -0.32 },
    ],
  },
  kanchana: {
    file: "kanchana", west: 664166, south: 1505797, bridges: () => import("./kanchana.js"),
    places: [
      { name: "กาญจนาภิเษก", note: "187.6 ม.", e: 666196, n: 1507604, h: 189 },
      { name: "แม่น้ำเจ้าพระยา", e: 666466, n: 1507297, h: 0, area: true },
    ],
    home: { yaw: -0.9, pitch: 0.12, dist: 0.2, x: 0.008, y: 0.066 },
    flight: [
      { yaw: 1.2, pitch: 0.16, dist: 0.24, x: 0.008, y: 0.066 },
      { yaw: 2.3, pitch: 0.16, dist: 0.26, x: 0.008, y: 0.066 },
      { yaw: 3.3, pitch: 0.2, dist: 0.28, x: 0.008, y: 0.066 },
      { yaw: 4.4, pitch: 0.2, dist: 0.28, x: 0.008, y: 0.066 },
      { yaw: 5.5, pitch: 0.15, dist: 0.26, x: 0.008, y: 0.066 },
    ],
  },
  phut: {
    file: "phut", west: 659766, south: 1517441, bridges: () => import("./phut.js"),
    places: [
      { name: "สะพานพุทธ", e: 661921, n: 1519395, h: 20 },
      { name: "พระปกเกล้า", e: 662022, n: 1519361, h: 16 },
      { name: "วัดอรุณ", e: 660981, n: 1519878, h: 0, area: true },
      { name: "พระบรมมหาราชวัง", e: 661309, n: 1520611, h: 0, area: true },
      { name: "เยาวราช", e: 662866, n: 1519491, h: 0, area: true },
      { name: "แม่น้ำเจ้าพระยา", e: 661516, n: 1519541, h: 0, area: true },
    ],
    home: { yaw: 0.3, pitch: 0.15, dist: 0.085, x: -0.006, y: 0.052 },
    flight: [
      { yaw: 1.5, pitch: 0.17, dist: 0.1, x: 0.0, y: 0.055 },
      { yaw: 2.6, pitch: 0.22, dist: 0.18, x: 0, y: 0.05 },
      { yaw: 3.7, pitch: 0.2, dist: 0.14, x: -0.005, y: 0.055 },
      { yaw: 4.7, pitch: 0.18, dist: 0.13, x: -0.005, y: 0.055 },
      { yaw: 5.7, pitch: 0.18, dist: 0.17, x: 0, y: 0.05 },
    ],
  },
  arun: {
    file: "phut", up: 0.0085, near: 0.03, west: 659766, south: 1517441, bridges: () => import("./phut.js"),
    places: [
      { name: "วัดอรุณ", note: "81.85 ม.", e: 660981, n: 1519878, h: 84 },
      { name: "วัดโพธิ์", e: 661358, n: 1520161, h: 44 },
      { name: "วัดพระแก้ว", e: 661366, n: 1520756, h: 42 },
      { name: "สะพานพุทธ", e: 661921, n: 1519395, h: 20 },
      { name: "แม่น้ำเจ้าพระยา", e: 661096, n: 1520141, h: 0, area: true },
    ],
    home: { yaw: 1.15, pitch: 0.13, dist: 0.055, x: -0.224, y: -0.054 },
    flight: [
      { yaw: 1.9, pitch: 0.2, dist: 0.05, x: -0.224, y: -0.054 },
      { yaw: 2.8, pitch: 0.3, dist: 0.055, x: -0.224, y: -0.054 },
      { yaw: 3.9, pitch: 0.24, dist: 0.05, x: -0.224, y: -0.054 },
      { yaw: 5.0, pitch: 0.2, dist: 0.055, x: -0.224, y: -0.054 },
      { yaw: 6.3, pitch: 0.18, dist: 0.06, x: -0.222, y: -0.056 },
    ],
  },
  kaew: {
    file: "phut", up: 0.004, near: 0.03, west: 659766, south: 1517441, bridges: () => import("./phut.js"),
    places: [
      { name: "วัดพระแก้ว", e: 661366, n: 1520756, h: 42 },
      { name: "พระที่นั่งจักรี", e: 661233, n: 1520584, h: 48 },
      { name: "วัดโพธิ์", e: 661358, n: 1520161, h: 44 },
      { name: "วัดอรุณ", note: "81.85 ม.", e: 660981, n: 1519878, h: 84 },
      { name: "แม่น้ำเจ้าพระยา", e: 661096, n: 1520141, h: 0, area: true },
    ],
    home: { yaw: -0.55, pitch: 0.36, dist: 0.05, x: -0.136, y: -0.248 },
    flight: [
      { yaw: 0.4, pitch: 0.36, dist: 0.05, x: -0.136, y: -0.248 },
      { yaw: 1.1, pitch: 0.36, dist: 0.09, x: -0.15, y: -0.22 },
      { yaw: 2.2, pitch: 0.36, dist: 0.075, x: -0.135, y: -0.13 },
      { yaw: 3.3, pitch: 0.36, dist: 0.055, x: -0.135, y: -0.125 },
      { yaw: 4.5, pitch: 0.45, dist: 0.11, x: -0.14, y: -0.19 },
    ],
  },
  thong: {
    file: "phut", up: 0.006, near: 0.03, west: 659766, south: 1517441, bridges: () => import("./phut.js"),
    places: [
      { name: "ภูเขาทอง", note: "76.5 ม.", e: 662898, n: 1521013, h: 79 },
      { name: "โลหะปราสาท", note: "36 ม.", e: 662628, n: 1521121, h: 38 },
      { name: "เสาชิงช้า", e: 662310, n: 1520787, h: 23 },
      { name: "วัดสุทัศน์", e: 662291, n: 1520700, h: 32 },
      { name: "วัดพระแก้ว", e: 661366, n: 1520756, h: 42 },
    ],
    home: { yaw: 0.9, pitch: 0.2, dist: 0.05, x: 0.212, y: -0.312 },
    flight: [
      { yaw: 1.9, pitch: 0.24, dist: 0.05, x: 0.205, y: -0.316 },
      { yaw: 2.7, pitch: 0.36, dist: 0.07, x: 0.18, y: -0.325 },
      { yaw: 3.7, pitch: 0.38, dist: 0.05, x: 0.15, y: -0.333 },
      { yaw: 4.6, pitch: 0.38, dist: 0.09, x: 0.1, y: -0.28 },
      { yaw: 5.5, pitch: 0.32, dist: 0.045, x: 0.077, y: -0.256 },
      { yaw: 6.4, pitch: 0.34, dist: 0.11, x: 0.15, y: -0.29 },
    ],
  },
};
const LEG = 7000; // milliseconds from one to the next

const LIGHT = `
uniform vec3 sun, sunlight, skylight, low, high, glow, eye; uniform float night;
vec3 sky(vec3 d) {
  float y = max(d.y, 0.);
  vec3 c = mix(low, high, 1. - exp(-y * 6.));
  // After sunset the west stays orange and the east turns blue.
  float to = .5 + .5 * dot(normalize(d.xz + 1e-5), normalize(sun.xz + 1e-5));
  c = mix(c, glow, dot(glow, vec3(.4)) * (.12 + .88 * to * to) * exp(-y * 7.));
  float s = max(dot(d, sun), 0.);
  return c + sunlight * (pow(s, 6.) * .12 + pow(s, 90.) * .25);
}
vec3 haze(vec3 c, vec3 at) {
  vec3 to = at - eye; float far = length(to);
  vec3 d = to / far; d.y = 0.;
  return mix(c, sky(normalize(d)), 1. - exp(-pow(far * .92, 2.6)));
}
uniform highp sampler2DShadow dark; uniform mat4 toSun; uniform float shade;
float lit(vec3 at) {
  vec3 p = (toSun * vec4(at, 1.)).xyz * .5 + .5;
  if (p.x < 0. || p.y < 0. || p.x > 1. || p.y > 1. || p.z > 1.) return 1.;
  vec2 t = 1. / vec2(textureSize(dark, 0)); float s = 0.;
  for (int i = 0; i < 4; i++) s += texture(dark, vec3(p.xy + t * (vec2(i & 1, i >> 1) - .5) * 1.4, p.z));
  return mix(1., s * .25, shade);
}
float hash(vec2 p) { vec3 q = fract(vec3(p.xyx) * .1031); q += dot(q, q.yzx + 33.33); return fract((q.x + q.y) * q.z); }
`;

const SKY_V = `
uniform vec3 ax, ay, az; uniform vec2 half_; out vec3 dir;
void main() {
  vec2 p = vec2[3](vec2(-1.,-1.), vec2(3.,-1.), vec2(-1.,3.))[gl_VertexID];
  dir = ax * p.x * half_.x + ay * p.y * half_.y - az;
  gl_Position = vec4(p, 1., 1.);
}`;
const SKY_F = LIGHT + `
in vec3 dir; out vec4 o;
void main() { o = vec4(sky(normalize(dir)) + (hash(gl_FragCoord.xy) - .5) / 200., 1.); }`;

const GROUND_V = `
uniform mat4 view; out vec3 at;
void main() {
  vec2 p = vec2[6](vec2(-1.,-1.), vec2(1.,-1.), vec2(-1.,1.), vec2(-1.,1.), vec2(1.,-1.), vec2(1.,1.))[gl_VertexID] * 5.;
  at = vec3(p.x, 0., p.y); gl_Position = view * vec4(at, 1.);
}`;
// The picture holds water in red, parks in green and roads in blue; their colours follow the hour.
const GROUND_F = LIGHT + `
in vec3 at; out vec4 o; uniform sampler2D plan; uniform float tall;
void main() {
  vec2 uv = at.xz + .5;
  vec2 rim = smoothstep(vec2(.5), vec2(.46), abs(at.xz));
  vec3 k = texture(plan, uv).rgb * rim.x * rim.y;
  float water = smoothstep(.3, .7, k.r), road = k.b * (1. - water);
  vec3 c = mix(vec3(.33, .34, .35), vec3(.13, .27, .13), k.g * (1. - water));
  c = mix(c, vec3(.45, .45, .46), smoothstep(.15, .8, road) * .8);
  c = mix(c, vec3(.16, .20, .27), tall * (1. - .5 * k.g) * .85);
  c *= skylight + sunlight * max(sun.y, 0.) * lit(at);
  c += vec3(1., .56, .2) * road * road * night * .62;
  vec3 d = normalize(at - eye), n = normalize(vec3(sin(at.x * 2900. + at.z * 900.) * .012, 1., sin(at.z * 2300. - at.x * 700.) * .012));
  vec3 r = reflect(d, n); r.y = abs(r.y);
  float f = .12 + .88 * pow(1. - max(dot(-d, n), 0.), 4.);
  c = mix(c, mix(vec3(.10, .15, .15) * (skylight + sunlight * max(sun.y, 0.)), sky(r), f) + sunlight * pow(max(dot(r, sun), 0.), 160.) * .8 + vec3(.012, .03, .06) * night, water);
  o = vec4(haze(c, at), 1.);
}`;

const HOUSE_V = `
layout(location=0) in vec4 a;    // east, south, height, metres along the wall
layout(location=1) in vec4 b;    // the way it faces, and a number of its own
layout(location=2) in vec2 c;    // the height of its roof; which building it is
uniform mat4 view; uniform float mark;
out vec3 at; out vec2 wall; flat out vec3 n; flat out float own, top, chosen;
void main() {
  at = vec3(a.x / ${UNIT}. - .5, a.z / ${UNIT}., a.y / ${UNIT}. - .5);
  wall = vec2(a.w, a.z) * .1; n = b.xyz; own = b.w; top = c.x * .1; chosen = c.y == mark ? 1. : 0.;
  gl_Position = view * vec4(at, 1.);
}`;
const HOUSE_F = LIGHT + `
in vec3 at; in vec2 wall; flat in vec3 n; flat in float own, top, chosen; out vec4 o; uniform float tall;
vec3 ramp(float h) {
  vec3 c = mix(vec3(.12, .30, .55), vec3(.10, .62, .70), smoothstep(5., 25., h));
  c = mix(c, vec3(.95, .85, .40), smoothstep(25., 80., h));
  c = mix(c, vec3(.96, .45, .22), smoothstep(80., 170., h));
  return mix(c, vec3(.93, .16, .38), smoothstep(170., 300., h));
}
void main() {
  bool roof = n.y > .5;
  float o1 = fract(own * 91.7), o2 = fract(own * 37.3);
  float glass = smoothstep(45., 110., top) * step(.35, o1);
  vec3 c = mix(mix(vec3(.60, .57, .53), vec3(.78, .76, .73), o1), vec3(.62, .50, .42), step(.82, o2) * step(top, 30.) * .7);
  c = mix(c, vec3(.30, .38, .46), glass * .8);
  if (roof) c = mix(c, vec3(.52, .51, .50), .5);
  c = mix(c, ramp(top), tall);
  // Windows, one to a storey and about three metres; blended away where they'd be under a pixel.
  vec2 g = wall / vec2(3.1, 3.4), w = fwidth(g), q = fract(g);
  float clear = roof ? 0. : 1. - smoothstep(.35, .9, max(w.x, w.y));
  vec2 e = max(w, .02);
  float pane = smoothstep(.14, .14 + e.x, q.x) * smoothstep(.9, .9 - e.x, q.x) * smoothstep(.22, .22 + e.y, q.y) * smoothstep(.88, .88 - e.y, q.y);
  float hole = roof ? 0. : mix(.48, pane, clear);
  c *= 1. - hole * mix(.42, .2, tall);
  float face = max(dot(n, sun), 0.);
  vec3 light = skylight * (roof ? 1. : .62 + .2 * n.x * n.x) * (.62 + .38 * smoothstep(0., 22., wall.y)) + sunlight * face * lit(at + n * .0005);
  light += tall * night * vec3(.62, .66, .74) * (roof ? 1. : .6 + .3 * abs(n.x));
  vec3 col = c * light;
  vec3 d = normalize(at - eye);
  if (!roof) { vec3 r = reflect(d, n); r.y = abs(r.y); col = mix(col, sky(r), hole * (.10 + .32 * glass) * (1. - tall * .8)); }
  float share = mix(.16, .42, smoothstep(12., 70., top)) * (.6 + .8 * o2);
  // Far away, one lamp stands for a block of windows, so towers still sparkle.
  vec2 block = exp2(max(vec2(0.), ceil(log2(w * 1.7)))); float size = max(block.x, block.y);
  vec2 cell = floor(g / block); float near = step(size, 1.5);
  float on = step(1. - share, hash(cell + own * 517. + size)) * (.55 + .9 * hash(cell.yx + own * 91.));
  vec3 lamp = mix(vec3(1., .66, .32), vec3(.80, .90, 1.), step(.7, hash(cell.yy + own * 71.)) * .8);
  col += lamp * on * mix(mix(.62, .4, smoothstep(2., 16., size)), pane * 1.25, near * clear) * (roof ? 0. : 1.) * night * mix(1.1, .12, tall);
  // Street light catches the foot of the walls.
  col += vec3(1., .55, .22) * (roof ? 0. : .10) * exp(-wall.y / 9.) * night;
  col = mix(col, vec3(.25, .85, 1.) * (.55 + .45 * face + .25 * float(roof)), chosen * .72);
  o = vec4(haze(col, at), 1.);
}`;
// The bridge and the railway: concrete, road, footway, track or metal, and lamplight on the road.
const SPAN_V = `
layout(location=0) in vec3 a; layout(location=1) in vec3 b; layout(location=2) in vec4 c;
uniform mat4 view; uniform float mark; out vec3 at, n; out vec2 way; flat out float kind, chosen, who;
void main() { at = a; n = b; way = c.xy; kind = c.z; who = c.w; chosen = c.w == mark ? 1. : 0.; gl_Position = view * vec4(a, 1.); }`;
const SPAN_F = LIGHT + `
in vec3 at, n; in vec2 way; flat in float kind, chosen; out vec4 o; uniform float tall;
float line(float d, float wide) { float w = max(fwidth(d), .001); return clamp((wide - abs(d)) / w + .5, 0., 1.) * min(1., 2. * wide / w); }
void main() {
  vec3 m = normalize(n), c = vec3(.66, .65, .62);
  float road = step(.5, kind) * step(kind, 1.5), track = step(2.5, kind) * step(kind, 3.5);
  if (road > .5) {
    // Lanes of 3.25 m, as many as the number says.
    float n = floor((kind - 1.) * 20. + .5), t = way.x / 3.25 + n * .5, d = (abs(fract(t + .5) - .5)) * 3.25, w = max(fwidth(way.x), .001);
    float dash = smoothstep(.0, .1, abs(fract(way.y / 9.) - .5) - .16);
    c = vec3(.25, .25, .26) + .5 * clamp((.08 - d) / w + .5, 0., 1.) * min(1., .16 / w) * (t > .5 && t < n - .5 ? dash : 1.) * step(-.1, t) * step(t, n + .1);
  }
  if (track > .5) c = vec3(.40, .39, .38) - .2 * line(abs(abs(way.x) - 2.) - .72, .06);
  bool gold = kind > 4.5 && kind < 5.5, tower = kind > 5.5 && kind < 6.5;
  if (kind > 3.5) c = gold ? vec3(.86, .62, .20) : tower ? vec3(.82, .80, .75) : kind > 8.5 ? vec3(.88, .70, .18) : kind > 7.5 ? vec3(.17, .36, .16) : kind > 6.5 ? vec3(.36, .50, .43) : vec3(.42, .44, .46);
  bool painted = kind > 99.;
  if (painted) {
    // Temples: three numbers of 0 to 31, and whether it is set with small tiles.
    float k = kind - 100., tile = step(32768., k); k -= tile * 32768.;
    c = pow(vec3(floor(k / 1024.), mod(floor(k / 32.), 32.), mod(k, 32.)) / 31., vec3(1.25));
    vec2 q = way / .45; float sharp = clamp(1.6 - length(fwidth(q)), 0., 1.);
    c *= 1. + tile * sharp * (hash(floor(q)) - .5) * .32;
  }
  c = mix(c, vec3(.42, .47, .55) * (1. - .45 * road), tall * .7);
  vec3 light = skylight * (.68 + .32 * m.y) + sunlight * max(dot(m, sun), 0.) * lit(at + m * .0005);
  light += tall * night * vec3(.5, .54, .62) * (.7 + .3 * m.y);
  vec3 col = c * light;
  // On the road, a pool of light below each lamp.
  float far = (fract(way.y / ${LAMPS}. + .5) - .5) * ${LAMPS}.;
  float pool = mix(.5, .34 + .5 * exp(-far * far / 60.), 1. - smoothstep(.5, 5., fwidth(way.y)));
  col += vec3(1., .60, .26) * night * pool * (kind > .5 && kind < 2.5 ? .75 : kind < .5 ? .10 + .05 * m.y : 0.);
  // The pylon is floodlit from below, its gold brightest; steel trusses catch the road's light.
  float up = at.y * ${SIDE}.;
  if (tower) col += vec3(1., .80, .52) * night * (.30 + .55 * exp(-up / 70.)) * (.75 + .25 * m.x);
  if (painted) col += c * vec3(1., .74, .44) * night * (.5 + .5 * exp(-up / 60.)) * (.85 + .15 * m.x) * (1. - .45 * max(m.y, 0.));
  if (gold) col += vec3(1., .70, .22) * night * .85;
  if (kind > 6.5 && kind < 7.5) col += vec3(.75, .85, .62) * night * .22;
  if (kind > 7.5 && kind < 8.5) col += vec3(.45, .55, .25) * night * .2;
  if (kind > 8.5 && !painted) col += vec3(1., .74, .22) * night * (.25 + .5 * exp(-max(up - 45., 0.) / 60.));
  col = mix(col, vec3(.25, .85, 1.) * .8, chosen * .6);
  o = vec4(haze(col, at), 1.);
}`;
const SPAN_PICK_F = `flat in float who; out vec4 o; void main() { o = vec4(mod(who, 256.), floor(who / 256.), 255., 255.) / 255.; }`;
const LAMP_V = LIGHT + `
layout(location=0) in vec3 a; uniform mat4 view; uniform float zoom, least; out float k;
void main() {
  gl_Position = view * vec4(a, 1.); float size = zoom / gl_Position.w;
  gl_PointSize = max(size, least); k = min(1., size / least + .25) * exp(-pow(distance(a, eye) * .92, 2.6)) * night;
}`;
// Cables: ribbons that face the camera and never get thinner than about a pixel, only fainter.
const STAY_V = LIGHT + `
layout(location=0) in vec3 a; layout(location=1) in vec3 b; layout(location=2) in float edge;
uniform mat4 view; uniform vec2 px; uniform float zoom, least; out vec4 c;
void main() {
  vec4 p = view * vec4(a, 1.), q = view * vec4(a + b * .002, 1.);
  vec2 d = (q.xy / q.w - p.xy / p.w) * px; d /= max(length(d), 1e-6);
  float real = zoom / p.w, w = max(real, least);
  p.xy += vec2(-d.y, d.x) * edge * w / px * p.w; gl_Position = p;
  vec3 col = vec3(.90, .68, .26) * (skylight + sunlight * .7) + vec3(1., .70, .26) * night * (.45 + .5 * exp(-a.y * ${SIDE}. / 60.));
  c = vec4(haze(col, a), clamp(real / least, .4, 1.));
}`;
const STAY_F = "in vec4 c; out vec4 o; void main() { o = c; }";
const LAMP_F = `
in float k; out vec4 o;
void main() { float d = length(gl_PointCoord - .5) * 2.; o = vec4(vec3(1., .72, .40) * k * (pow(max(0., 1. - d), 2.) * .8 + smoothstep(.3, .1, d)), 1.); }`;
const CAST_F = "void main() {}";
const PICK_F = `flat in float who; out vec4 o; void main() { o = vec4(mod(who, 256.), floor(who / 256.), 255., 255.) / 255.; }`;
const PICK_V = `
layout(location=0) in vec4 a; layout(location=2) in vec2 c; uniform mat4 view; flat out float who;
void main() { who = c.y; gl_Position = view * vec4(a.x / ${UNIT}. - .5, a.z / ${UNIT}., a.y / ${UNIT}. - .5, 1.); }`;

const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const unit = (a) => { const l = Math.hypot(...a) || 1; return a.map((v) => v / l); };
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const mix = (a, b, t) => a.map((v, i) => v + (b[i] - v) * t);
const ease = (a, b, v) => { const t = clamp((v - a) / (b - a), 0, 1); return t * t * (3 - 2 * t); };
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e; };

/** Where the sun stands over Bangkok today at an hour of Thai time: [east, up, south]. */
function sunAt(hour) {
  const rad = Math.PI / 180, day = Math.floor((Date.now() + 7 * 36e5) / 864e5) - 10957.5 + (hour - 7) / 24; // from J2000
  const g = (357.529 + 0.98560028 * day) * rad, q = 280.459 + 0.98564736 * day;
  const l = (q + 1.915 * Math.sin(g) + 0.02 * Math.sin(2 * g)) * rad, tilt = 23.439 * rad;
  const ra = Math.atan2(Math.cos(tilt) * Math.sin(l), Math.cos(l)), dec = Math.asin(Math.sin(tilt) * Math.sin(l));
  const turn = (280.46062 + 360.98564737 * day + LON) * rad - ra, la = LAT * rad;
  return [-Math.cos(dec) * Math.sin(turn), Math.sin(la) * Math.sin(dec) + Math.cos(la) * Math.cos(dec) * Math.cos(turn),
    -(Math.cos(la) * Math.sin(dec) - Math.sin(la) * Math.cos(dec) * Math.cos(turn))];
}

/** Cuts a plain ring into triangles by its ears; `out` gets three corner numbers for each. */
function ears(x, y, n, out) {
  if (n === 4) {
    // A four-sided roof is cut from its inward corner, if it has one.
    let s = 0;
    for (let i = 0; i < 4; i++) { const a = (i + 3) & 3, c = (i + 1) & 3; if ((x[i] - x[a]) * (y[c] - y[i]) - (y[i] - y[a]) * (x[c] - x[i]) < 0) s = i; }
    out.push(s, (s + 1) & 3, (s + 2) & 3, s, (s + 2) & 3, (s + 3) & 3);
    return;
  }
  const v = Array.from({ length: n }, (_, i) => i);
  const area = (a, b, c) => (x[b] - x[a]) * (y[c] - y[a]) - (y[b] - y[a]) * (x[c] - x[a]);
  let i = 0, missed = 0;
  while (v.length > 3) {
    const m = v.length, a = v[(i + m - 1) % m], b = v[i % m], c = v[(i + 1) % m];
    let ok = area(a, b, c) > 0;
    for (let k = 0; ok && k < m; k++) { const p = v[k]; if (p !== a && p !== b && p !== c && area(a, b, p) >= 0 && area(b, c, p) >= 0 && area(c, a, p) >= 0) ok = false; }
    if (ok || missed > m) { out.push(a, b, c); v.splice(i % m, 1); missed = 0; } else { i++; missed++; }
    i %= v.length;
  }
  out.push(v[0], v[1], v[2]);
}

/** Unpacks a scene's buildings and stands the buildings up. */
async function build(file) {
  const [r, names] = await Promise.all([fetch(`img/3d/${file}.bin`), fetch(`img/3d/${file}-names.json`).then((r) => r.json())]);
  if (!r.ok) throw new Error("can't load the buildings");
  const buf = await new Response(r.body.pipeThrough(new DecompressionStream("deflate"))).arrayBuffer();
  const [n, steps] = new Uint32Array(buf, 0, 2), b = new Uint8Array(buf, 8), all = 7 * n + 2 * steps;
  if (b.length !== all * 2) throw new Error(`${file}.bin has the wrong size`);
  const get = (i) => b[i] | (b[all + i] << 8);
  const corners = steps + n, V = new DataView(new ArrayBuffer((steps + n) * 5 * 20)), I = [];
  const info = new Map(), roof = [], X = [], Y = [];
  let vert = 0, at = 7 * n, x0 = 0, y0 = 0;
  const point = (x, y, z, along, nx, ny, nz, own, top, who) => {
    const o = vert * 20;
    V.setUint16(o, x, true); V.setUint16(o + 2, y, true); V.setUint16(o + 4, z, true); V.setUint16(o + 6, along, true);
    V.setInt8(o + 8, nx * 127); V.setInt8(o + 9, ny * 127); V.setInt8(o + 10, nz * 127); V.setInt8(o + 11, own);
    V.setUint16(o + 12, top, true); V.setUint16(o + 14, who, true);
    return vert++;
  };
  for (let i = 0; i < n; i++) {
    const m = get(i), top = get(n + i), base = get(2 * n + i), how = get(3 * n + i), name = get(4 * n + i);
    // Buildings without a number share those after the named ones.
    const who = name || names.length + 1 + i, own = (i * 53) % 127;
    x0 = (x0 + get(5 * n + i)) & 65535; y0 = (y0 + get(6 * n + i)) & 65535;
    X[0] = x0; Y[0] = y0;
    for (let k = 1; k < m; k++, at++) { X[k] = (X[k - 1] + get(at)) & 65535; Y[k] = (Y[k - 1] + get(at + steps)) & 65535; }
    const old = info.get(who);
    if (!old || old.top < top) info.set(who, { top, how, name: names[name - 1] || "" });
    let along = 0; const first = vert;
    for (let k = 0; k < m; k++) point(X[k], Y[k], top, 0, 0, 1, 0, own, top, who);
    roof.length = 0; ears(X, Y, m, roof);
    for (const t of roof) I.push(first + t);
    for (let k = 0; k < m; k++) {
      const j = (k + 1) % m, dx = X[j] - X[k], dy = Y[j] - Y[k], l = Math.hypot(dx, dy) || 1, nx = dy / l, nz = -dx / l;
      const p = point(X[k], Y[k], base, along, nx, 0, nz, own, top, who); point(X[k], Y[k], top, along, nx, 0, nz, own, top, who);
      along = Math.min(65535, along + l);
      point(X[j], Y[j], base, along, nx, 0, nz, own, top, who); point(X[j], Y[j], top, along, nx, 0, nz, own, top, who);
      I.push(p, p + 2, p + 1, p + 1, p + 2, p + 3);
    }
  }
  return { V: new Uint8Array(V.buffer, 0, vert * 20), I: new Uint32Array(I), info, corners };
}

/** Where the flight is after `t` legs: a smooth curve through its points, turning one way. */
function flight(legs, t) {
  const n = legs.length, i = Math.floor(t), f = t - i, out = {};
  const at = (j, k) => legs[((j % n) + n) % n][k] + (k === "yaw" ? Math.floor(j / n) * 2 * Math.PI : 0);
  for (const k in legs[0]) {
    const [a, b, c, d] = [-1, 0, 1, 2].map((o) => at(i + o, k));
    out[k] = b + 0.5 * f * (c - a + f * (2 * a - 5 * b + 4 * c - d + f * (3 * (b - c) + d - a)));
  }
  return out;
}

async function start(box) {
  const stage = box.querySelector(".stage"), say = box.querySelector(".read"), wait = box.querySelector(".wait");
  const canvas = el("canvas"), gl = context(canvas, { antialias: true, alpha: false });
  if (!gl) { box.classList.add("flat"); return; }
  let P, city, scene = SCENES[box.dataset.scene] || SCENES.sathon;
  try {
    P = { sky: program(gl, SKY_V, SKY_F), ground: program(gl, GROUND_V, GROUND_F), house: program(gl, HOUSE_V, HOUSE_F), cast: program(gl, PICK_V, CAST_F), pick: program(gl, PICK_V, PICK_F),
      span: program(gl, SPAN_V, SPAN_F), spanCast: program(gl, SPAN_V, CAST_F), spanPick: program(gl, SPAN_V, SPAN_PICK_F), lamp: program(gl, LAMP_V, LAMP_F), stay: program(gl, STAY_V, STAY_F) };
    city = await load(scene);
  } catch (e) { console.warn(e); box.classList.add("flat"); return; }
  const none = gl.createVertexArray();

  /** Fetches a scene, builds it and hands it to the graphics card. */
  async function load(scene) {
    const [houses, plan, made] = await Promise.all([build(scene.file), image(`img/3d/${scene.file}-ground${small ? "-s" : ""}.webp`), scene.bridges().then((m) => m.make(SIDE))]);
    const kept = [], c = { info: houses.info, count: houses.I.length, parts: made.I.length, bulbs: made.lamps.length / 3, cables: made.stays.length / 7 };
    const array = (parts, type, size, index) => {
      const v = gl.createVertexArray(); gl.bindVertexArray(v); kept.push(() => gl.deleteVertexArray(v));
      for (const [target, data] of [[gl.ARRAY_BUFFER, parts], [gl.ELEMENT_ARRAY_BUFFER, index]]) if (data) { const b = gl.createBuffer(); gl.bindBuffer(target, b); gl.bufferData(target, data, gl.STATIC_DRAW); kept.push(() => gl.deleteBuffer(b)); }
      type.forEach(([n, kind, whole, at], i) => { gl.vertexAttribPointer(i, n, kind, whole, size, at); gl.enableVertexAttribArray(i); });
      return v;
    };
    c.houses = array(houses.V, [[4, gl.UNSIGNED_SHORT, false, 0], [4, gl.BYTE, true, 8], [2, gl.UNSIGNED_SHORT, false, 12]], 20, houses.I);
    c.spans = array(made.V, [[3, gl.FLOAT, false, 0], [3, gl.FLOAT, false, 12], [4, gl.FLOAT, false, 24]], 40, made.I);
    c.lamps = array(made.lamps, [[3, gl.FLOAT, false, 0]], 12);
    c.stays = array(made.stays, [[3, gl.FLOAT, false, 0], [3, gl.FLOAT, false, 12], [1, gl.FLOAT, false, 24]], 28);
    gl.bindVertexArray(null);
    gl.activeTexture(gl.TEXTURE0); c.plan = texture(gl, plan); kept.push(() => gl.deleteTexture(c.plan));
    for (const [who, name, ...about] of made.about) c.info.set(who, { name, about });
    c.drop = () => kept.forEach((f) => f());
    return c;
  }
  /** Draws the bridges and railway with one of their three programs. */
  const span = (p, view) => { gl.useProgram(p.p); gl.uniformMatrix4fv(p.u.view, false, view); gl.bindVertexArray(city.spans); gl.drawElements(gl.TRIANGLES, city.parts, gl.UNSIGNED_INT, 0); };

  // The sun's own view of the city, for the shadows.
  const S = Math.min(small ? 2048 : 3072, gl.getParameter(gl.MAX_TEXTURE_SIZE)), dark = gl.createTexture(), under = gl.createFramebuffer();
  gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, dark);
  gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, S, S);
  for (const [k, v] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_MAG_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE], [gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE], [gl.TEXTURE_COMPARE_FUNC, gl.LEQUAL]]) gl.texParameteri(gl.TEXTURE_2D, k, v);
  gl.bindFramebuffer(gl.FRAMEBUFFER, under); gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, dark, 0); gl.drawBuffers([gl.NONE]);
  // One pixel, for asking which building is under a tap.
  const one = gl.createFramebuffer(); gl.bindFramebuffer(gl.FRAMEBUFFER, one);
  for (const [a, f] of [[gl.COLOR_ATTACHMENT0, gl.RGBA8], [gl.DEPTH_ATTACHMENT, gl.DEPTH_COMPONENT24]]) { const r = gl.createRenderbuffer(); gl.bindRenderbuffer(gl.RENDERBUFFER, r); gl.renderbufferStorage(gl.RENDERBUFFER, f, 1, 1); gl.framebufferRenderbuffer(gl.FRAMEBUFFER, a, gl.RENDERBUFFER, r); }
  gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  gl.activeTexture(gl.TEXTURE0); gl.enable(gl.DEPTH_TEST); gl.depthFunc(gl.LEQUAL);

  const range = box.querySelector("#hour"), clock = box.querySelector("output"), play = box.querySelector("[data-play]"), fly = box.querySelector("[data-fly]");
  const cam = { ...scene.home }, goal = { ...scene.home };
  let legs = [scene.home, ...scene.flight];
  let W = 1, H = 1, vw = 1, vh = 1, m, eye, axes, half, sky, castAt = null, tall = 0, mark = -1;
  let flying = !calm.matches, flown = 0, away = 0, playing = false, shown = false, queued = 0, before = 0;
  // Opens a little after today's sunset, when the lamps come on.
  let hour = 16; while (hour < 20 && sunAt(hour)[1] > -0.075) hour += 0.05;

  function light() {
    const sun = sunAt(hour), up = (Math.asin(sun[1]) * 180) / Math.PI;
    const day = ease(-7, 16, up), dusk = ease(-11, -1, up) * (1 - ease(3, 20, up)), full = ease(-1, 5, up);
    const west = [1.0, 0.52, 0.26];
    sky = {
      sun, night: 1 - ease(-4, 5, up),
      low: mix(mix([0.075, 0.115, 0.23], [0.72, 0.81, 0.90], day), [0.36, 0.33, 0.50], dusk * 0.6),
      glow: west.map((v) => v * dusk),
      high: mix(mix([0.012, 0.022, 0.06], [0.20, 0.43, 0.78], day), [0.14, 0.18, 0.40], dusk * 0.6),
      sunlight: mix([1.0, 0.45, 0.18], [1.0, 0.95, 0.86], ease(0, 26, up)).map((v) => v * full * 1.05),
      skylight: mix(mix([0.12, 0.165, 0.30], [0.47, 0.54, 0.64], day), [0.42, 0.33, 0.40], dusk * 0.5),
      shade: full,
    };
    castAt = null;
    range.value = hour; const min = Math.round(hour * 60);
    clock.textContent = `${String((min / 60) | 0).padStart(2, "0")}:${String(min % 60).padStart(2, "0")} น.`;
  }
  /** Draws the shadows for the present sun: a straight-on view that just holds the city. */
  function shadows() {
    const z = sky.sun, x = unit(cross(Math.abs(z[1]) > 0.99 ? [0, 0, -1] : [0, 1, 0], z)), y = cross(z, x), lo = [9, 9, 9], hi = [-9, -9, -9];
    for (let i = 0; i < 8; i++) { const p = [(i & 1) - 0.5, i & 2 ? 0.074 : 0, (i >> 2) - 0.5]; [x, y, z].forEach((a, k) => { const v = dot(a, p); lo[k] = Math.min(lo[k], v); hi[k] = Math.max(hi[k], v); }); }
    const s = [0, 1, 2].map((k) => 2 / (hi[k] - lo[k]) * (k === 2 ? -1 : 1)), t = [0, 1, 2].map((k) => (-(hi[k] + lo[k]) / (hi[k] - lo[k])) * (k === 2 ? -1 : 1));
    castAt = [x[0] * s[0], y[0] * s[1], z[0] * s[2], 0, x[1] * s[0], y[1] * s[1], z[1] * s[2], 0, x[2] * s[0], y[2] * s[1], z[2] * s[2], 0, t[0], t[1], t[2], 1];
    if (!sky.shade) return;
    gl.bindFramebuffer(gl.FRAMEBUFFER, under); gl.viewport(0, 0, S, S); gl.clear(gl.DEPTH_BUFFER_BIT);
    gl.useProgram(P.cast.p); gl.uniformMatrix4fv(P.cast.u.view, false, castAt); gl.bindVertexArray(city.houses);
    gl.enable(gl.POLYGON_OFFSET_FILL); gl.polygonOffset(2, 4);
    gl.drawElements(gl.TRIANGLES, city.count, gl.UNSIGNED_INT, 0);
    span(P.spanCast, castAt);
    gl.disable(gl.POLYGON_OFFSET_FILL); gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, W, H);
  }
  // A narrow screen steps back a little, so more than one tower fits.
  const narrow = () => Math.max(1, 1.15 / Math.max(0.9, vw / vh));
  function aim() {
    const target = [cam.x, scene.up ?? 0.022, cam.y], back = cam.dist * narrow() * (1 + 0.8 * away), pitch = Math.min(1.5, cam.pitch + 0.3 * away);
    eye = [target[0] + back * Math.cos(pitch) * Math.sin(cam.yaw), Math.max(0.006, target[1] + back * Math.sin(pitch)), target[2] + back * Math.cos(pitch) * Math.cos(cam.yaw)];
    const z = unit(sub(eye, target)), x = unit(cross([0, 1, 0], z)), y = cross(z, x);
    axes = { x, y, z }; half = Math.tan((36 * Math.PI) / 360);
    const f = 1 / half, n = 0.004, r = 8, A = (r + n) / (n - r), B = (2 * r * n) / (n - r), s = f / (vw / vh);
    const t = [-dot(x, eye), -dot(y, eye), -dot(z, eye)];
    m = [x[0] * s, y[0] * f, z[0] * A, -z[0], x[1] * s, y[1] * f, z[1] * A, -z[1], x[2] * s, y[2] * f, z[2] * A, -z[2], t[0] * s, t[1] * f, t[2] * A + B, -t[2]];
  }
  let tags = [];
  const label = () => { tags.forEach((g) => g.t.remove()); tags = scene.places.map((s) => {
    const t = el("span", s.area ? "tag area" : "tag"), w = el("em"); w.append(el("b", "", s.name)); if (s.note) w.append(" " + s.note); t.append(w); stage.append(t);
    return { t, w: [(s.e - scene.west) / SIDE - 0.5, s.h / SIDE + 0.002, 0.5 - (s.n - scene.south) / SIDE], wide: 0 };
  }); };
  label();
  function names() {
    const taken = [];
    for (const g of tags) {
      const c = [0, 1, 3].map((i) => m[i] * g.w[0] + m[4 + i] * g.w[1] + m[8 + i] * g.w[2] + m[12 + i]);
      const x = ((c[0] / c[2]) * 0.5 + 0.5) * vw, y = (0.5 - (c[1] / c[2]) * 0.5) * vh, w = (g.wide = g.wide || g.t.firstChild.offsetWidth) / 2 + 6;
      // Earlier names win; none runs under the reading, the buttons or the edge.
      const ok = c[2] > 0 && c[2] < 1.25 && x > w && x < vw - w && y > 40 && y < vh - 6 && !(y < 110 && x - w < 250) && !(x + w > vw - 60 && y < 290) &&
        !taken.some((o) => Math.abs(o.x - x) < o.w + w && Math.abs(o.y - y) < 30);
      if (ok) taken.push({ x, y, w });
      g.t.style.opacity = ok ? 1 : 0; g.t.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px)`;
    }
  }
  function use(p) {
    const u = p.u; gl.useProgram(p.p);
    for (const k of ["sun", "sunlight", "skylight", "low", "high", "glow"]) if (u[k]) gl.uniform3fv(u[k], sky[k]);
    if (u.eye) gl.uniform3fv(u.eye, eye); if (u.night) gl.uniform1f(u.night, sky.night); if (u.shade) gl.uniform1f(u.shade, sky.shade);
    if (u.view) gl.uniformMatrix4fv(u.view, false, m); if (u.toSun) gl.uniformMatrix4fv(u.toSun, false, castAt);
    if (u.dark) gl.uniform1i(u.dark, 1); if (u.plan) gl.uniform1i(u.plan, 0); if (u.tall) gl.uniform1f(u.tall, tall); if (u.mark) gl.uniform1f(u.mark, mark);
    return u;
  }
  function draw() {
    aim(); if (!castAt) shadows();
    gl.clear(gl.DEPTH_BUFFER_BIT); gl.bindVertexArray(none);
    const u = use(P.sky); gl.uniform3fv(u.ax, axes.x); gl.uniform3fv(u.ay, axes.y); gl.uniform3fv(u.az, axes.z); gl.uniform2f(u.half_, half * (vw / vh), half);
    gl.depthMask(false); gl.drawArrays(gl.TRIANGLES, 0, 3); gl.depthMask(true);
    use(P.ground); gl.drawArrays(gl.TRIANGLES, 0, 6);
    use(P.house); gl.bindVertexArray(city.houses); gl.drawElements(gl.TRIANGLES, city.count, gl.UNSIGNED_INT, 0);
    use(P.span); span(P.span, m);
    gl.enable(gl.BLEND); gl.depthMask(false);
    if (city.cables) {
      const l = use(P.stay); gl.uniform2f(l.px, W / 2, H / 2); gl.uniform1f(l.zoom, ((0.12 / SIDE) * H) / (2 * half)); gl.uniform1f(l.least, 0.6 * Math.max(1, H / vh));
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA); gl.bindVertexArray(city.stays); gl.drawArrays(gl.TRIANGLES, 0, city.cables);
    }
    if (sky.night > 0.02) {
      const l = use(P.lamp); gl.uniform1f(l.zoom, ((5 / SIDE) * H) / (2 * half)); gl.uniform1f(l.least, 2.2 * Math.max(1, H / vh));
      gl.blendFunc(gl.ONE, gl.ONE);
      gl.bindVertexArray(city.lamps); gl.drawArrays(gl.POINTS, 0, city.bulbs);
    }
    gl.depthMask(true); gl.disable(gl.BLEND);
    names(); needle.style.transform = `rotate(${cam.yaw}rad)`;
  }
  function frame(now) {
    queued = 0;
    if (!shown || document.hidden) { before = 0; return; }
    const dt = before ? Math.min(60, now - before) : 16; before = now;
    if (flying) { flown += dt / LEG; Object.assign(goal, flight(legs, flown)); }
    if (playing) { hour += dt * 0.0009; if (hour > +range.max) hour = +range.min; light(); }
    const k = 1 - Math.exp(-dt / 90); let moving = flying || playing;
    for (const n in cam) { const d = goal[n] - cam[n]; if (Math.abs(d) > 1e-4) { cam[n] += d * (calm.matches ? 1 : k); moving = true; } else cam[n] = goal[n]; }
    draw();
    if (moving) next(); else before = 0;
  }
  const next = () => { if (!queued) queued = requestAnimationFrame(frame); };
  function fit() {
    vw = stage.clientWidth || 1; vh = stage.clientHeight || 1;
    const d = Math.min(devicePixelRatio || 1, 2, Math.sqrt(2.4e6 / (vw * vh)));
    W = canvas.width = Math.round(vw * d); H = canvas.height = Math.round(vh * d);
    gl.viewport(0, 0, W, H); draw(); next();
  }
  const limit = () => { goal.pitch = clamp(goal.pitch, 0.07, 1.5); goal.dist = clamp(goal.dist, scene.near ?? 0.09, 1.3); goal.x = clamp(goal.x, -0.46, 0.46); goal.y = clamp(goal.y, -0.46, 0.46); };
  const change = () => { if (flying) soar(false); limit(); next(); };
  /** Starts or stops the flight; it goes on from the point on its way nearest to the camera. */
  function soar(on) {
    if (on) {
      const turn = 2 * Math.PI, n = legs.length; let best = 9;
      for (let t = 0; t < n; t += 0.1) { const p = flight(legs, t), w = p.yaw - goal.yaw, d = Math.hypot(p.x - goal.x, p.y - goal.y) + Math.abs(w - Math.round(w / turn) * turn) * 0.3; if (d < best) { best = d; flown = t; } }
      const w = Math.round((flight(legs, flown).yaw - cam.yaw) / turn) * turn; cam.yaw += w; goal.yaw += w;
    }
    flying = on; fly.setAttribute("aria-pressed", on); fly.textContent = on ? "หยุดบิน" : "บินชมเมือง"; next();
  }
  // Scrolling down to the city brings the camera in from afar.
  function approach() {
    const r = stage.getBoundingClientRect(), v = calm.matches || box.classList.contains("full") ? 0 : ease(0.12, 0.95, r.top / innerHeight);
    if (v !== away) { away = v; next(); }
  }
  function pan(dx, dy) {
    const k = (goal.dist * 0.65 * narrow()) / vh, c = Math.cos(cam.yaw), s = Math.sin(cam.yaw);
    goal.x -= (dx * c + dy * s) * k; goal.y -= (-dx * s + dy * c) * k;
  }
  function read(x, y) {
    gl.bindFramebuffer(gl.FRAMEBUFFER, one);
    gl.viewport(-Math.floor((x / vw) * W), -Math.floor((1 - y / vh) * H), W, H);
    gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.useProgram(P.pick.p); gl.uniformMatrix4fv(P.pick.u.view, false, m); gl.bindVertexArray(city.houses); gl.drawElements(gl.TRIANGLES, city.count, gl.UNSIGNED_INT, 0);
    span(P.spanPick, m);
    const px = new Uint8Array(4); gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null); gl.viewport(0, 0, W, H);
    const who = px[3] ? px[0] + px[1] * 256 : -1, b = city.info.get(who);
    mark = b ? who : -1;
    if (b && b.about) say.replaceChildren(el("b", "", b.name), ...b.about.map((t) => el("span", "", t)));
    else if (b) {
      const tallness = Math.round(b.top / 10).toLocaleString("en-US");
      say.replaceChildren(el("b", "", b.name || "อาคาร"), el("span", "", b.how === 0 ? `สูง ${tallness} ม.` : `สูงประมาณ ${tallness} ม.`),
        el("span", "", ["จากข้อมูลความสูงของอาคาร", "คิดจากจำนวนชั้น", "Google วัดจากภาพดาวเทียม ปี 2023", "ไม่มีข้อมูลความสูง ใช้ค่าประมาณ"][b.how]));
    } else say.replaceChildren(el("span", "", "แตะที่ตึกหรือสะพานเพื่อดูข้อมูล"));
    next();
  }

  // Fingers and mouse, as on the terrain: on the page one finger turns the city sideways and
  // scrolls the page up and down; full screen, one finger does everything.
  const held = new Map(); let gone = 0, from = null, wheel = false;
  const place = (e) => { const r = stage.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
  stage.addEventListener("pointerdown", (e) => { if (e.target.closest("button")) return; stage.setPointerCapture(e.pointerId); held.set(e.pointerId, place(e)); gone = held.size === 1 ? 0 : 99; from = null; wheel = true; });
  stage.addEventListener("pointermove", (e) => {
    const old = held.get(e.pointerId); if (!old) return;
    const now = place(e), dx = now[0] - old[0], dy = now[1] - old[1];
    held.set(e.pointerId, now); gone += Math.abs(dx) + Math.abs(dy);
    if (held.size === 1) {
      if (gone < 6) return;
      if (e.buttons === 2 || e.shiftKey) pan(dx, dy);
      else { goal.yaw -= dx * 0.0065; if (e.pointerType !== "touch" || box.classList.contains("full")) goal.pitch += dy * 0.005; }
    } else if (held.size === 2) {
      const [a, b] = [...held.values()], d = Math.hypot(a[0] - b[0], a[1] - b[1]), c = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], g = Math.atan2(b[1] - a[1], b[0] - a[0]);
      if (from) { goal.dist *= from.d / Math.max(20, d); pan(c[0] - from.c[0], c[1] - from.c[1]); let w = g - from.g; if (w > Math.PI) w -= 2 * Math.PI; if (w < -Math.PI) w += 2 * Math.PI; goal.yaw += w; }
      from = { d, c, g };
    }
    change();
  });
  const drop = (e) => { const was = held.get(e.pointerId); held.delete(e.pointerId); from = null; if (was && e.type === "pointerup" && gone < 6) { if (flying) soar(false); read(...was); } };
  stage.addEventListener("pointerup", drop); stage.addEventListener("pointercancel", drop);
  stage.addEventListener("pointerleave", () => { if (!held.size) wheel = false; });
  stage.addEventListener("contextmenu", (e) => e.preventDefault());
  // The wheel scrolls the page until the city has been clicked.
  stage.addEventListener("wheel", (e) => { if (!(wheel || e.ctrlKey || box.classList.contains("full"))) return; e.preventDefault(); goal.dist *= Math.exp(clamp(e.deltaY * (e.deltaMode ? 20 : 1), -120, 120) * (e.ctrlKey ? 0.008 : 0.0016)); change(); }, { passive: false });
  stage.addEventListener("keydown", (e) => {
    if (e.target !== stage) return;
    const f = { ArrowLeft: () => (goal.yaw -= 0.15), ArrowRight: () => (goal.yaw += 0.15), ArrowUp: () => (goal.pitch += 0.1), ArrowDown: () => (goal.pitch -= 0.1), "+": () => (goal.dist *= 0.85), "=": () => (goal.dist *= 0.85), "-": () => (goal.dist /= 0.85) }[e.key];
    if (f) { e.preventDefault(); f(); change(); }
  });

  const needle = box.querySelector(".north i"), turn = 2 * Math.PI;
  const acts = {
    in: () => (goal.dist *= 0.75), out: () => (goal.dist /= 0.75),
    tilt: () => (goal.pitch = goal.pitch > 1.1 ? scene.home.pitch : 1.5),
    north: () => (goal.yaw = Math.round(goal.yaw / turn) * turn),
    home: () => Object.assign(goal, scene.home, { yaw: scene.home.yaw + Math.round((goal.yaw - scene.home.yaw) / turn) * turn }),
  };
  box.querySelectorAll("[data-do]").forEach((b) => b.addEventListener("click", () => { acts[b.dataset.do](); change(); }));
  const full = box.querySelector("[data-full]");
  const wide = (on) => { box.classList.toggle("full", on); document.documentElement.classList.toggle("held", on); full.setAttribute("aria-pressed", on); full.textContent = on ? "ปิดเต็มจอ" : "เต็มจอ"; approach(); };
  full.addEventListener("click", () => wide(!box.classList.contains("full")));
  addEventListener("keydown", (e) => { if (e.key === "Escape" && box.classList.contains("full")) { wide(false); full.focus(); } });
  box.querySelectorAll("[data-look]").forEach((b) => b.addEventListener("click", () => {
    box.querySelectorAll("[data-look]").forEach((o) => o.setAttribute("aria-pressed", o === b));
    tall = b.dataset.look === "tall" ? 1 : 0; box.dataset.legend = b.dataset.look; next();
  }));
  const run = (on) => { playing = on; play.setAttribute("aria-pressed", on); play.textContent = on ? "หยุด" : "เล่นทั้งวัน"; next(); };
  play.addEventListener("click", () => run(!playing));
  fly.addEventListener("click", () => soar(!flying));
  // The other part of the city takes this one's place once it is ready.
  let wanted = null;
  const visit = async (b) => {
    const to = SCENES[b.dataset.scene]; if (wanted === to || (!wanted && scene === to)) return;
    wanted = to; wait.hidden = false; let fresh;
    try { fresh = to.file === scene.file ? city : await load(to); } catch (e) { console.warn(e); if (wanted === to) { wanted = null; wait.hidden = true; } return; }
    if (wanted !== to) { if (fresh !== city) fresh.drop(); return; }
    if (fresh !== city) { city.drop(); city = fresh; } scene = to; wanted = null; mark = -1; castAt = null; wait.hidden = true;
    legs = [scene.home, ...scene.flight]; Object.assign(cam, scene.home); Object.assign(goal, scene.home); flown = 0;
    box.querySelectorAll("[data-scene]").forEach((o) => o.setAttribute("aria-pressed", o === b));
    b.parentElement.scrollLeft = b.offsetLeft - (b.parentElement.clientWidth - b.offsetWidth) / 2;
    say.replaceChildren(el("span", "", "แตะที่ตึกหรือสะพานเพื่อดูข้อมูล"));
    label(); next();
  };
  box.querySelectorAll("button[data-scene]").forEach((b) => b.addEventListener("click", () => visit(b)));
  addEventListener("scroll", approach, { passive: true });
  range.addEventListener("input", () => { if (playing) run(false); hour = +range.value; light(); next(); });

  light(); hour = +range.value; approach();
  if (flying) soar(true);
  stage.prepend(canvas); wait.hidden = true; box.classList.add("ready");
  canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); shown = false; box.classList.remove("ready"); box.classList.add("flat"); });
  fit();
  new ResizeObserver(fit).observe(stage);
  new IntersectionObserver((es) => { shown = es[es.length - 1].isIntersecting; if (shown) next(); }).observe(stage);
  document.addEventListener("visibilitychange", next);
  // for tests
  window.arutCity = { goal, cam, draw, read, sunAt, get info() { return city.info; }, get size() { return (city.count + city.parts) / 3; }, stop: () => soar(false), flight: (t) => flight(legs, t), at: (h) => { hour = h; light(); } };
}

const box = document.querySelector("#skyline");
if (box) {
  const near = new IntersectionObserver((es) => { if (es.some((e) => e.isIntersecting)) { near.disconnect(); start(box); } }, { rootMargin: "250px" });
  near.observe(box);
}
