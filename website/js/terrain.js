// Doi Inthanon in 3D: a 36 × 36 km block of real elevation that visitors turn, zoom and read
// heights from. Loaded only when the page comes near it, and drawn only when something changes.
import { context, program, image, grid, texture, small, calm } from "./gl.js";

// The block, in metres of WGS 84 / UTM zone 47N, and its heights: 513 × 513 points.
const WEST = 428843.24, SOUTH = 2037374.22, SIDE = 36000, N = 513, BASE = 100;
const PLACES = [
  { name: "ดอยอินทนนท์", note: "2,565 ม.", lat: 18.5885, lon: 98.4867, peak: true },
  { name: "แม่แจ่ม", lat: 18.4989, lon: 98.364 },
  { name: "บ้านขุนกลาง", lat: 18.5375, lon: 98.525 },
];
const HOME = { yaw: 0.62, pitch: 0.46, dist: 1.34, x: 0, y: 0 };

const BLOCK_V = `
layout(location=0) in vec3 a; // x, y in 0..1 (east, south), height in metres; a skirt's foot is below 0
uniform mat4 view; uniform float up;
out vec2 uv; out float h; out vec3 at;
void main() {
  uv = a.xy; h = a.z;
  at = vec3(a.x - .5, (max(a.z, 0.) - ${BASE}.) * up, a.y - .5);
  gl_Position = view * vec4(at, 1.);
}`;
const BLOCK_F = `
in vec2 uv; in float h; in vec3 at; out vec4 o;
uniform sampler2D pic; uniform float lines, side; uniform vec3 eye;
void main() {
  vec3 c;
  if (side > .5) {
    float band = .5 + .5 * sin(h * .021);
    c = mix(vec3(.10, .17, .30), vec3(.20, .32, .50), clamp(h / 1800., 0., 1.)) * (.86 + .16 * band);
  } else {
    c = texture(pic, uv).rgb;
    float w = max(fwidth(h), .001);
    float a = 1. - smoothstep(.5, 1.5, abs(fract(h / 100. + .5) - .5) * 100. / w);
    float b = 1. - smoothstep(.6, 1.7, abs(fract(h / 500. + .5) - .5) * 500. / w);
    float thin = clamp(45. / w, 0., 1.);
    c = mix(c, vec3(1., .97, .85), max(a * .38 * thin, b * .8) * lines);
  }
  float far = smoothstep(1.2, 3.4, distance(at, eye));
  o = vec4(mix(c, vec3(.10, .19, .34), far * .5), 1.);
}`;

function toUtm(lat, lon) {
  // Transverse Mercator on WGS 84, zone 47 (Snyder 1987, eq. 8-9 to 8-13).
  const a = 6378137, f = 1 / 298.257223563, e2 = f * (2 - f), p2 = e2 / (1 - e2), k = 0.9996;
  const q = (lat * Math.PI) / 180, s = Math.sin(q), c = Math.cos(q), t = Math.tan(q) ** 2, C = p2 * c * c;
  const v = a / Math.sqrt(1 - e2 * s * s), A = (((lon - 99) * Math.PI) / 180) * c;
  const m = a * ((1 - e2 / 4 - (3 * e2 * e2) / 64 - (5 * e2 ** 3) / 256) * q
    - ((3 * e2) / 8 + (3 * e2 * e2) / 32 + (45 * e2 ** 3) / 1024) * Math.sin(2 * q)
    + ((15 * e2 * e2) / 256 + (45 * e2 ** 3) / 1024) * Math.sin(4 * q) - ((35 * e2 ** 3) / 3072) * Math.sin(6 * q));
  return [
    500000 + k * v * (A + ((1 - t + C) * A ** 3) / 6),
    k * (m + v * Math.tan(q) * ((A * A) / 2 + ((5 - t + 9 * C + 4 * C * C) * A ** 4) / 24)),
  ];
}
function toLatLon(e, n) {
  // Newton's steps back through toUtm: two reach well under a metre here.
  let lat = n / 110600, lon = 99 + (e - 500000) / (111320 * Math.cos((lat * Math.PI) / 180));
  for (let i = 0; i < 4; i++) {
    const [x, y] = toUtm(lat, lon);
    lat += (n - y) / 110600;
    lon += (e - x) / (111320 * Math.cos((lat * Math.PI) / 180));
  }
  return [lat, lon];
}

const sub = (a, b) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
const cross = (a, b) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const unit = (a) => { const l = Math.hypot(...a) || 1; return a.map((v) => v / l); };
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text) e.textContent = text; return e; };

async function start(box) {
  const stage = box.querySelector(".stage"), say = box.querySelector(".read"), wait = box.querySelector(".wait");
  const canvas = el("canvas");
  const gl = context(canvas, { antialias: true, alpha: true });
  if (!gl) { box.classList.add("flat"); return; }
  const size = small ? "-s" : "";
  let hs, prog, pics = {};
  const load = (n) => (pics[n] = pics[n] || image(`img/3d/inthanon-${n}${size}.webp`).then((im) => { const t = texture(gl, im); return t; }));
  try {
    prog = program(gl, BLOCK_V, BLOCK_F);
    [hs] = await Promise.all([grid("img/3d/inthanon.bin", N, N), load("sat")]);
  } catch (e) { console.warn(e); box.classList.add("flat"); return; }

  // The surface, and the four sides of the block.
  const step = small ? 2 : 1, M = (N - 1) / step + 1;
  const P = new Float32Array((M * M + 8 * M) * 3), I = new Uint32Array((M - 1) * (M - 1) * 6 + 4 * (M - 1) * 6);
  let p = 0, q = 0;
  for (let j = 0; j < M; j++) for (let i = 0; i < M; i++) { P[p++] = i / (M - 1); P[p++] = j / (M - 1); P[p++] = hs[j * step * N + i * step]; }
  for (let j = 0; j < M - 1; j++) for (let i = 0; i < M - 1; i++) { const a = j * M + i; I[q++] = a; I[q++] = a + M; I[q++] = a + 1; I[q++] = a + 1; I[q++] = a + M; I[q++] = a + M + 1; }
  const top = q;
  for (let s = 0; s < 4; s++) for (let k = 0; k < M; k++) {
    const i = s === 0 ? k : s === 1 ? M - 1 : s === 2 ? k : 0, j = s === 0 ? 0 : s === 1 ? k : s === 2 ? M - 1 : k;
    const v = p / 3;
    P[p++] = i / (M - 1); P[p++] = j / (M - 1); P[p++] = hs[j * step * N + i * step];
    P[p++] = i / (M - 1); P[p++] = j / (M - 1); P[p++] = BASE;
    if (k < M - 1) { I[q++] = v; I[q++] = v + 1; I[q++] = v + 2; I[q++] = v + 2; I[q++] = v + 1; I[q++] = v + 3; }
  }
  gl.bindVertexArray(gl.createVertexArray());
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, P, gl.STATIC_DRAW);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, I, gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0); gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
  gl.enable(gl.DEPTH_TEST); gl.useProgram(prog.p); gl.activeTexture(gl.TEXTURE0); gl.uniform1i(prog.u.pic, 0);

  const heightAt = (u, v) => {
    const x = clamp(u, 0, 1) * (N - 1), y = clamp(v, 0, 1) * (N - 1), i = Math.min(N - 2, x | 0), j = Math.min(N - 2, y | 0), f = x - i, g = y - j, a = j * N + i;
    return (hs[a] * (1 - f) + hs[a + 1] * f) * (1 - g) + (hs[a + N] * (1 - f) + hs[a + N + 1] * f) * g;
  };
  const cam = { ...HOME }, goal = { ...HOME };
  let ex = 1.6, lines = 0, pic = await load("sat"), W = 1, H = 1, vw = 1, vh = 1, m, eye, axes, half;
  let turning = !calm.matches, shown = false, queued = 0, before = 0, mark = null;
  const up = () => ex / SIDE;
  const world = (u, v, h) => [u - 0.5, (h - BASE) * up(), v - 0.5];

  function aim() {
    const target = [cam.x, (heightAt(cam.x + 0.5, cam.y + 0.5) * 0.45) * up() - 0.05 * Math.min(1, cam.dist / HOME.dist), cam.y];
    // A narrow screen steps back so the block still fits.
    const back = cam.dist * Math.max(1, 1.42 / Math.max(0.5, vw / vh));
    eye = [target[0] + back * Math.cos(cam.pitch) * Math.sin(cam.yaw), target[1] + back * Math.sin(cam.pitch), target[2] + back * Math.cos(cam.pitch) * Math.cos(cam.yaw)];
    // Never under the ground.
    eye[1] = Math.max(eye[1], (heightAt(eye[0] + 0.5, eye[2] + 0.5) - BASE) * up() + 0.02);
    const z = unit(sub(eye, target)), x = unit(cross([0, 1, 0], z)), y = cross(z, x);
    axes = { x, y, z }; half = Math.tan((36 * Math.PI) / 360);
    const f = 1 / half, a = vw / vh, n = 0.01, r = 8, A = (r + n) / (n - r), B = (2 * r * n) / (n - r);
    const t = [-dot(x, eye), -dot(y, eye), -dot(z, eye)], s = f / a;
    m = [x[0] * s, y[0] * f, z[0] * A, -z[0], x[1] * s, y[1] * f, z[1] * A, -z[1], x[2] * s, y[2] * f, z[2] * A, -z[2], t[0] * s, t[1] * f, t[2] * A + B, -t[2]];
  }
  const project = (w) => {
    const c = [0, 1, 3].map((i) => m[i] * w[0] + m[4 + i] * w[1] + m[8 + i] * w[2] + m[12 + i]);
    return [((c[0] / c[2]) * 0.5 + 0.5) * vw, (0.5 - (c[1] / c[2]) * 0.5) * vh, c[2]];
  };
  /** Where a ray from the camera first meets the ground, as [u, v], or null. */
  function meet(dir) {
    const roof = (2600 - BASE) * up();
    let t = dir[1] < 0 && eye[1] > roof ? (roof - eye[1]) / dir[1] : 0, prev = t;
    for (let i = 0; i < 1500 && t < 6; i++) {
      const w = [eye[0] + dir[0] * t, eye[1] + dir[1] * t, eye[2] + dir[2] * t];
      const inside = Math.abs(w[0]) <= 0.5 && Math.abs(w[2]) <= 0.5;
      if (inside && w[1] <= (heightAt(w[0] + 0.5, w[2] + 0.5) - BASE) * up()) {
        let a = prev, b = t;
        for (let k = 0; k < 14; k++) { const c = (a + b) / 2, g = [eye[0] + dir[0] * c, eye[1] + dir[1] * c, eye[2] + dir[2] * c]; if (g[1] <= (heightAt(g[0] + 0.5, g[2] + 0.5) - BASE) * up()) b = c; else a = c; }
        return { u: eye[0] + dir[0] * b + 0.5, v: eye[2] + dir[2] * b + 0.5, t: b };
      }
      if (w[1] < 0) return null;
      prev = t; t += 0.003;
    }
    return null;
  }
  const ray = (x, y) => {
    const a = ((x / vw) * 2 - 1) * half * (vw / vh), b = (1 - (y / vh) * 2) * half;
    return unit([0, 1, 2].map((i) => axes.x[i] * a + axes.y[i] * b - axes.z[i]));
  };

  // Names stand on the terrain and hide behind it.
  const tags = PLACES.map((s) => {
    const [e, n] = toUtm(s.lat, s.lon);
    const t = el("span", "tag" + (s.peak ? " peak" : "")); const w = el("em"); w.append(el("b", "", s.name)); if (s.note) w.append(" " + s.note); t.append(w);
    stage.append(t);
    return { t, u: (e - WEST) / SIDE, v: 1 - (n - SOUTH) / SIDE };
  });
  const pin = el("i", "pin"); pin.hidden = true; stage.append(pin);
  function put(node, u, v, lift) {
    const w = world(u, v, heightAt(u, v)); w[1] += lift;
    const [x, y] = project(w), to = sub(w, eye), d = Math.hypot(...to), hit = meet(unit(to));
    const seen = !(hit && hit.t < d - 0.02) && x > 0 && x < vw && y > 0 && y < vh;
    node.style.opacity = seen ? 1 : 0;
    node.style.transform = `translate(${x.toFixed(1)}px,${y.toFixed(1)}px)`;
  }
  function draw() {
    aim();
    gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.uniformMatrix4fv(prog.u.view, false, m); gl.uniform1f(prog.u.up, up()); gl.uniform1f(prog.u.lines, lines); gl.uniform3fv(prog.u.eye, eye);
    gl.bindTexture(gl.TEXTURE_2D, pic);
    gl.uniform1f(prog.u.side, 0); gl.drawElements(gl.TRIANGLES, top, gl.UNSIGNED_INT, 0);
    gl.uniform1f(prog.u.side, 1); gl.drawElements(gl.TRIANGLES, q - top, gl.UNSIGNED_INT, top * 4);
    tags.forEach((g) => put(g.t, g.u, g.v, 0.012));
    if (mark) put(pin, mark.u, mark.v, 0.002);
    needle.style.transform = `rotate(${cam.yaw}rad)`;
  }
  function frame(now) {
    queued = 0;
    if (!shown || document.hidden) { before = 0; return; }
    const dt = before ? Math.min(60, now - before) : 16; before = now;
    if (turning) goal.yaw += dt * 0.00006;
    const k = 1 - Math.exp(-dt / 90); let moving = turning;
    for (const n in cam) { const d = goal[n] - cam[n]; if (Math.abs(d) > 1e-4) { cam[n] += d * (calm.matches ? 1 : k); moving = true; } else cam[n] = goal[n]; }
    draw();
    if (moving) next(); else before = 0;
  }
  const next = () => { if (!queued) queued = requestAnimationFrame(frame); };
  function fit() {
    vw = stage.clientWidth || 1; vh = stage.clientHeight || 1;
    const d = Math.min(devicePixelRatio || 1, 2, Math.sqrt(2.6e6 / (vw * vh)));
    W = canvas.width = Math.round(vw * d); H = canvas.height = Math.round(vh * d);
    gl.viewport(0, 0, W, H); draw(); next();
  }
  const limit = () => { goal.pitch = clamp(goal.pitch, 0.14, 1.5); goal.dist = clamp(goal.dist, 0.32, 2.3); goal.x = clamp(goal.x, -0.46, 0.46); goal.y = clamp(goal.y, -0.46, 0.46); };
  const change = () => { turning = false; limit(); next(); };
  function pan(dx, dy) {
    const k = (goal.dist * 0.65 * Math.max(1, 1.42 / (vw / vh))) / vh, c = Math.cos(cam.yaw), s = Math.sin(cam.yaw);
    goal.x -= (dx * c + dy * s) * k; goal.y -= (-dx * s + dy * c) * k;
  }
  function read(x, y) {
    const hit = meet(ray(x, y)); if (!hit) return;
    mark = hit; pin.hidden = false;
    const e = WEST + hit.u * SIDE, n = SOUTH + (1 - hit.v) * SIDE, [lat, lon] = toLatLon(e, n);
    const num = (v) => Math.round(v).toLocaleString("en-US");
    say.replaceChildren(el("b", "", `สูงประมาณ ${num(heightAt(hit.u, hit.v))} ม.`), el("span", "", `${lat.toFixed(4)}°N ${lon.toFixed(4)}°E`), el("span", "", `UTM 47N ${num(e)} E ${num(n)} N`));
    next();
  }

  // Fingers and mouse. On the page, one finger turns the map sideways and scrolls the page up and
  // down; two fingers zoom and move. Full screen, one finger does everything.
  const held = new Map(); let gone = 0, from = null, wheel = false;
  const place = (e) => { const r = stage.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
  stage.addEventListener("pointerdown", (e) => { if (e.target.closest("button")) return; stage.setPointerCapture(e.pointerId); held.set(e.pointerId, place(e)); if (held.size === 1) { gone = 0; } else gone = 99; from = null; wheel = true; });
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
  const drop = (e) => { const was = held.get(e.pointerId); held.delete(e.pointerId); from = null; if (was && e.type === "pointerup" && gone < 6) { turning = false; read(...was); } };
  stage.addEventListener("pointerup", drop); stage.addEventListener("pointercancel", drop);
  stage.addEventListener("pointerleave", () => { if (!held.size) wheel = false; });
  stage.addEventListener("contextmenu", (e) => e.preventDefault());
  // The wheel scrolls the page until the map has been clicked.
  stage.addEventListener("wheel", (e) => { if (!(wheel || e.ctrlKey || box.classList.contains("full"))) return; e.preventDefault(); goal.dist *= Math.exp(clamp(e.deltaY * (e.deltaMode ? 20 : 1), -120, 120) * (e.ctrlKey ? 0.008 : 0.0016)); change(); }, { passive: false });
  stage.addEventListener("keydown", (e) => {
    if (e.target !== stage) return;
    const f = { ArrowLeft: () => (goal.yaw -= 0.15), ArrowRight: () => (goal.yaw += 0.15), ArrowUp: () => (goal.pitch += 0.1), ArrowDown: () => (goal.pitch -= 0.1), "+": () => (goal.dist *= 0.85), "=": () => (goal.dist *= 0.85), "-": () => (goal.dist /= 0.85) }[e.key];
    if (f) { e.preventDefault(); f(); change(); }
  });

  const needle = box.querySelector(".north i");
  const acts = {
    in: () => (goal.dist *= 0.75), out: () => (goal.dist /= 0.75),
    tilt: () => (goal.pitch = goal.pitch > 1.1 ? HOME.pitch : 1.5),
    north: () => (goal.yaw = Math.round(goal.yaw / (2 * Math.PI)) * 2 * Math.PI),
    home: () => Object.assign(goal, HOME, { yaw: HOME.yaw + Math.round((goal.yaw - HOME.yaw) / (2 * Math.PI)) * 2 * Math.PI }),
  };
  box.querySelectorAll("[data-do]").forEach((b) => b.addEventListener("click", () => { acts[b.dataset.do](); change(); }));
  const full = box.querySelector("[data-full]");
  const wide = (on) => { box.classList.toggle("full", on); document.documentElement.classList.toggle("held", on); full.setAttribute("aria-pressed", on); full.textContent = on ? "ปิดเต็มจอ" : "เต็มจอ"; };
  full.addEventListener("click", () => wide(!box.classList.contains("full")));
  addEventListener("keydown", (e) => { if (e.key === "Escape" && box.classList.contains("full")) { wide(false); full.focus(); } });
  let asked = "sat";
  box.querySelectorAll("[data-pic]").forEach((b) => b.addEventListener("click", async () => {
    const n = (asked = b.dataset.pic);
    box.querySelectorAll("[data-pic]").forEach((o) => o.setAttribute("aria-pressed", o === b));
    box.dataset.legend = n;
    try { const t = await load(n); if (asked === n) { pic = t; next(); } } catch (e) { delete pics[n]; }
  }));
  const contour = box.querySelector("[data-lines]");
  contour.addEventListener("click", () => { lines = lines ? 0 : 1; contour.setAttribute("aria-pressed", !!lines); next(); });
  const range = box.querySelector("#rise"), shownRise = box.querySelector("output");
  range.addEventListener("input", () => { ex = +range.value; shownRise.textContent = ex.toFixed(1) + "×"; next(); });
  ex = +range.value;

  stage.prepend(canvas); wait.hidden = true; box.classList.add("ready");
  canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); shown = false; box.classList.remove("ready"); box.classList.add("flat"); });
  fit();
  new ResizeObserver(fit).observe(stage);
  new IntersectionObserver((es) => { shown = es[es.length - 1].isIntersecting; if (shown) next(); }).observe(stage);
  document.addEventListener("visibilitychange", next);
  window.arutTerrain = { goal, cam, draw, read, stop: () => { turning = false; }, toUtm, toLatLon }; // for tests
}

const box = document.querySelector("#terrain");
if (box) {
  const near = new IntersectionObserver((es) => { if (es.some((e) => e.isIntersecting)) { near.disconnect(); start(box); } }, { rootMargin: "250px" });
  near.observe(box);
}
