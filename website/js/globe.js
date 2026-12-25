// The globe at the top: it turns slowly, then comes in on Thailand. Drawn by casting a ray at a
// sphere for each pixel. The still picture (img/globe.webp) stays wherever this can't run.
import { context, program, image, texture, small, calm } from "./gl.js";

const VERTEX = `
const vec2 P[3] = vec2[3](vec2(-1.,-1.), vec2(3.,-1.), vec2(-1.,3.));
void main() { gl_Position = vec4(P[gl_VertexID], 0., 1.); }`;

const FRAGMENT = `
uniform vec2 centre; uniform float radius, spin, tilt, drift, glow;
uniform sampler2D day, nc, thai;
out vec4 o;
const float PI = 3.14159265, D = 4.;
const vec3 SUN = normalize(vec3(-.55, .62, .66));
void main() {
  // p: screen position in globe radii, with the outline of the sphere at 1.
  vec2 p = (gl_FragCoord.xy - centre) / radius;
  float r = length(p);
  vec3 sky = vec3(.25, .56, 1.);
  float lit = clamp(dot(normalize(vec3(p, .35)), SUN) * .8 + .45, 0., 1.);
  float edge = fwidth(r) * 1.2;
  float halo = (exp(-max(r - 1., 0.) * 9.) * .75 + exp(-max(r - 1., 0.) * 38.) * .5) * lit;
  vec4 air = vec4(sky * halo, halo * .85);
  if (r > 1. + edge) { o = air; return; }
  // The ray from a camera D radii away.
  vec2 q = p * min(1., .9995 / max(r, 1e-4)) / sqrt(D * D - 1.);
  vec3 dir = normalize(vec3(q, -1.));
  float b = D * dir.z, h = max(b * b - (D * D - 1.), 0.);
  vec3 n = vec3(0., 0., D) + dir * (-b - sqrt(h));
  float ct = cos(tilt), st = sin(tilt);
  vec3 g = vec3(n.x, n.y * ct + n.z * st, n.z * ct - n.y * st);
  float lon = atan(g.x, g.z) + spin, lat = asin(clamp(g.y, -1., 1.));
  vec2 uv = vec2(lon / (2. * PI) + .5, .5 - lat / PI);
  // The longitude jumps behind the globe: take the step that doesn't.
  vec2 w = vec2(fract(uv.x + .5), uv.y), dx = dFdx(uv), dy = dFdy(uv), ex = dFdx(w), ey = dFdy(w);
  if (abs(ex.x) < abs(dx.x)) dx = ex;
  if (abs(ey.x) < abs(dy.x)) dy = ey;
  vec3 c = textureGrad(day, uv, dx, dy).rgb;
  float sun = dot(n, SUN), up = smoothstep(-.12, .45, sun);
  float night = textureGrad(nc, uv, dx, dy).r;
  float cloud = textureGrad(nc, uv + vec2(drift, 0.), dx, dy).g;
  float water = smoothstep(.02, .2, c.b - max(c.r, c.g) * .95);
  c = pow(c, vec3(.9));
  vec3 col = c * (.05 + 1.12 * up);
  col += vec3(1., .72, .38) * pow(night, 1.5) * 1.5 * (1. - up);
  float shine = pow(max(dot(reflect(-SUN, n), normalize(vec3(-p * .2, 1.))), 0.), 22.);
  col += vec3(.8, .92, 1.) * shine * water * .4;
  col = mix(col, vec3(1.) * (.06 + .95 * up), cloud * .78 * (1. - .55 * glow));
  // Thailand: a tint, its outline and a glow around it.
  float turn = 2. * PI * floor((uv.x));
  vec2 t = vec2((degrees(lon - turn) - 96.) / 11., (22. - degrees(lat)) / 18.);
  if (t.x > 0. && t.x < 1. && t.y > 0. && t.y < 1.) {
    vec3 m = texture(thai, t).rgb;
    col = mix(col, vec3(.16, .62, 1.), m.g * .42 * glow);
    col += vec3(.2, .7, 1.) * m.b * .5 * glow;
    col = mix(col, vec3(.85, .97, 1.), clamp(m.r * 1.5, 0., 1.) * glow);
  }
  float rim = pow(1. - max(dot(n, -dir), 0.), 2.6);
  col += sky * rim * (.18 + .8 * lit) * .85;
  float a = 1. - smoothstep(1. - edge, 1. + edge, r);
  o = mix(air, vec4(min(col, 1.), 1.), a);
}`;

const DEG = Math.PI / 180;
const LAST = { lon: 100.6, tilt: -19, r: 1.1, y: 1.15, glow: 1 };
const FIRST = { lon: -75, tilt: 8, r: 0.37, y: 0.52, glow: 0 };
const TURN = 9500;

async function start() {
  const scene = document.querySelector(".scene");
  const still = scene && scene.querySelector("img");
  if (!scene || calm.matches) return;
  const canvas = document.createElement("canvas");
  canvas.setAttribute("aria-hidden", "true");
  const gl = context(canvas, { alpha: true, antialias: false, powerPreference: "low-power" });
  if (!gl) return;
  scene.classList.add("live");
  // The picture comes back if the globe isn't drawing within four seconds.
  const late = setTimeout(() => scene.classList.remove("live"), 4000);
  const giveUp = () => { clearTimeout(late); scene.classList.remove("live"); canvas.remove(); };
  let prog, ims;
  try {
    prog = program(gl, VERTEX, FRAGMENT);
    const s = small ? "-s" : "";
    ims = await Promise.all(["earth" + s, "earth-nc" + s, "thai"].map((n) => image(`img/3d/${n}.webp`)));
  } catch (e) { console.warn(e); return giveUp(); }
  if (gl.isContextLost()) return giveUp();
  const max = gl.getParameter(gl.MAX_TEXTURE_SIZE);
  if (ims[0].width > max) return giveUp();
  gl.useProgram(prog.p);
  gl.bindVertexArray(gl.createVertexArray());
  ims.forEach((im, i) => { gl.activeTexture(gl.TEXTURE0 + i); texture(gl, im, i < 2); });
  gl.uniform1i(prog.u.day, 0); gl.uniform1i(prog.u.nc, 1); gl.uniform1i(prog.u.thai, 2);
  clearTimeout(late);
  scene.classList.add("live");
  still.before(canvas);
  canvas.addEventListener("webglcontextlost", (e) => { e.preventDefault(); stopped = true; giveUp(); });

  let stopped = false, shown = true, queued = 0, clock = 0, before = 0, slow = 0, scale = 1;
  let push = 0, idle = 0, seen = false, held = null, W = 0, H = 0;
  function size() {
    const box = scene.getBoundingClientRect();
    // About 1.6 million pixels at most: sharp on a phone, bearable on a 4K screen.
    const d = Math.min(devicePixelRatio || 1, 2, Math.sqrt(1.6e6 / Math.max(1, box.width * box.height))) * scale;
    W = canvas.width = Math.max(1, Math.round(box.width * d));
    H = canvas.height = Math.max(1, Math.round(box.height * d));
    gl.viewport(0, 0, W, H);
  }
  function draw(ms) {
    const k = Math.min(1, ms / TURN);
    const e = k < 0.5 ? 4 * k * k * k : 1 - Math.pow(-2 * k + 2, 3) / 2; // for the turn
    const z = Math.max(0, (k - 0.38) / 0.62), c = z * z * (3 - 2 * z); // for coming in
    const at = (n) => FIRST[n] + (LAST[n] - FIRST[n]) * c;
    const sway = k < 1 ? 0 : Math.sin((ms - TURN) / 9000) * 5;
    // The still picture is 1600 × 1000 and fills the box; the globe is laid out the same way.
    const full = Math.max(H, W * 0.625);
    const whole = Math.min(H * FIRST.r, W * 0.42);
    const r = whole + (full * LAST.r - whole) * c;
    gl.uniform2f(prog.u.centre, W * 0.5 - W * 0.006 * c, H - (H * FIRST.y + (full * LAST.y - H * FIRST.y) * c));
    gl.uniform1f(prog.u.radius, r);
    gl.uniform1f(prog.u.spin, (FIRST.lon + (LAST.lon - FIRST.lon) * e + idle * (1 - e) + sway + push) * DEG);
    gl.uniform1f(prog.u.tilt, at("tilt") * DEG);
    gl.uniform1f(prog.u.drift, ms * 4e-7);
    gl.uniform1f(prog.u.glow, Math.max(0, (c - 0.55) / 0.45));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  }
  function frame(now) {
    queued = 0;
    if (stopped || !shown || document.hidden) { before = 0; return; }
    const dt = before ? now - before : 16;
    before = now;
    // It only turns until a good part of it is on screen; then the journey to Thailand starts.
    if (seen) clock += Math.min(dt, 60); else idle += Math.min(dt, 60) * 0.006;
    // A device that can't keep up draws fewer pixels.
    if (dt > 40 && dt < 400) slow++; else if (slow > 0) slow -= 0.5;
    if (slow > 12 && scale > 0.45) { scale *= 0.72; slow = 0; size(); }
    if (!held) push *= Math.exp(-dt / 1400);
    draw(clock);
    next();
  }
  function next() { if (!queued) queued = requestAnimationFrame(frame); }
  new ResizeObserver(() => { size(); draw(clock); }).observe(scene);
  new IntersectionObserver((es) => { const e = es[es.length - 1]; shown = e.isIntersecting; if (e.intersectionRatio > 0.4) seen = true; if (shown) next(); }, { threshold: [0, 0.45] }).observe(scene);
  document.addEventListener("visibilitychange", next);
  calm.addEventListener("change", () => { if (calm.matches) { stopped = true; giveUp(); } });
  // A sideways drag turns it by hand; let go and it comes back to Thailand.
  scene.addEventListener("pointerdown", (e) => { held = { id: e.pointerId, x: e.clientX, push }; scene.setPointerCapture(e.pointerId); });
  scene.addEventListener("pointermove", (e) => { if (held && held.id === e.pointerId) push = held.push - (e.clientX - held.x) * 0.16; });
  for (const t of ["pointerup", "pointercancel"]) scene.addEventListener(t, () => { held = null; });
  size();
  window.arutGlobe = { draw: (ms) => { stopped = true; draw(ms); }, clock: () => clock }; // a chosen moment, for tests
  next();
}
start();
