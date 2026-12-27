// What the 3D city's bridges, viaducts and railways are put together from. Lengths are metres from
// the city's north-west corner, x to the east and y to the south.

export const LAMPS = 28; // metres between street lamps
export const LANE = 3.25;
// What a face is made of. A road's number also tells how many lanes it has.
export const CONCRETE = 0, FOOT = 2, TRACK = 3, METAL = 4, GOLD = 5, LIT = 6, STEEL = 7, GREEN = 8, YELLOW = 9;
export const road = (lanes) => 1 + lanes * 0.05;

/** A colour from three numbers of 0 to 31; `tiled` breaks it up into small tiles. */
export const paint = (red, green, blue, tiled = true) => 100 + red * 1024 + green * 32 + blue + (tiled ? 32768 : 0);

/** From 0 to 1 and level at both ends. */
export const slope = (v) => { const t = Math.min(1, Math.max(0, v)); return t * t * (3 - 2 * t); };

/**
 * A line that can be asked for the point and the direction at any distance along it. `middle` is
 * how far east its middle is, or a place [x, y] it is nearest to; `shift` moves it sideways, to the right of its way.
 */
export function path(flat, middle = -1, shift = 0) {
  const p = [], at = [0];
  for (let i = 0; i < flat.length; i += 2) if (!i || flat[i] !== flat[i - 2] || flat[i + 1] !== flat[i - 1]) p.push([flat[i], flat[i + 1]]);
  for (let i = 1; i < p.length; i++) at.push(at[i - 1] + Math.hypot(p[i][0] - p[i - 1][0], p[i][1] - p[i - 1][1]));
  const long = at[at.length - 1];
  const raw = (s) => {
    let i = 1; while (i < p.length - 1 && at[i] < s) i++;
    const f = (s - at[i - 1]) / (at[i] - at[i - 1]);
    return [p[i - 1][0] + (p[i][0] - p[i - 1][0]) * f, p[i - 1][1] + (p[i][1] - p[i - 1][1]) * f];
  };
  const point = (s) => {
    const a = raw(Math.max(0, s - 4)), b = raw(Math.min(long, s + 4)), l = Math.hypot(b[0] - a[0], b[1] - a[1]);
    const dx = (b[0] - a[0]) / l, dy = (b[1] - a[1]) / l, c = raw(s);
    return { x: c[0] - dy * shift, y: c[1] + dx * shift, dx, dy };
  };
  let mid = 0;
  if (Array.isArray(middle)) { let best = 1e9; for (let s = 0; s <= long; s += 0.5) { const [x, y] = raw(s), d = Math.hypot(x - middle[0], y - middle[1]); if (d < best) { best = d; mid = s; } } }
  else while (mid < long && raw(mid)[0] < middle) mid += 0.5;
  return { long, mid, point };
}

/**
 * The depth of a girder `d` metres from mid-river: deepest over the river piers, `pier` from the
 * middle, and slimmest between them; `land` deep from the banks on.
 */
export function girder(d, pier, bank, slim, deep, land) {
  const a = Math.abs(d);
  if (a >= bank) return land;
  if (a <= pier) return slim + (deep - slim) * (a / pier) ** 2;
  return deep + (land - deep) * (1 - (1 - (a - pier) / (bank - pier)) ** 2);
}

/**
 * Collects the pieces. Each corner is ten numbers: place (3), facing (3), metres across and along
 * from the middle, what it is made of and whose it is.
 */
export function workshop(side) {
  const V = [], I = [], lamps = [], stays = [];
  const put = (x, up, y, n, across, along, kind, who) => V.push(x / side - 0.5, up / side, y / side - 0.5, n[0], n[1], n[2], across, along, kind, who) / 10 - 1;
  const quad = (a, b, c, d) => I.push(a, b, c, b, d, c);

  /** Draws a cross-section along a line. `faces(s)` gives [across, up, across, up, kind, centre] for each face, the metres across
   * then being counted from `centre`. */
  function sweep(line, stops, faces, who) {
    let last = null;
    for (const s of stops) {
      const p = line.point(s), row = [];
      for (const [t0, u0, t1, u1, kind, centre = 0] of faces(s)) {
        const l = Math.hypot(t1 - t0, u1 - u0) || 1, across = (u0 - u1) / l, n = [-p.dy * across, (t1 - t0) / l, p.dx * across];
        for (const [t, u] of [[t0, u0], [t1, u1]]) row.push(put(p.x - p.dy * t, u, p.y + p.dx * t, n, t - centre, s - line.mid, kind, who));
      }
      if (last) for (let i = 0; i < row.length; i += 2) quad(last[i], last[i + 1], row[i], row[i + 1]);
      last = row;
    }
  }
  /** An upright block at a place on a line: half its length, from and to across it, foot and top. */
  function block(line, s, half, t0, t1, foot, top, kind, who) {
    const p = line.point(s), at = (a, t) => [p.x + p.dx * a - p.dy * t, p.y + p.dy * a + p.dx * t];
    const c = [at(-half, t0), at(half, t0), at(half, t1), at(-half, t1)];
    const ways = [[p.dy, 0, -p.dx], [p.dx, 0, p.dy], [-p.dy, 0, p.dx], [-p.dx, 0, -p.dy]];
    for (let i = 0; i < 4; i++) {
      const a = c[i], b = c[(i + 1) % 4], v = [[a, foot], [b, foot], [a, top], [b, top]].map(([q, u]) => put(q[0], u, q[1], ways[i], 0, s - line.mid, kind, who));
      quad(...v);
    }
    quad(...[c[0], c[1], c[3], c[2]].map((q) => put(q[0], top, q[1], [0, 1, 0], 0, s - line.mid, kind, who)));
  }
  const stops = (line, step) => { const n = Math.ceil(line.long / step); return Array.from({ length: n + 1 }, (_, i) => (line.long * i) / n); };
  /** A solid between two four-sided outlines, each corner [x, up, y]. */
  function solid(foot, top, along, kind, who) {
    const c = [0, 1, 2].map((i) => [...foot, ...top].reduce((t, p) => t + p[i], 0) / 8);
    const face = (a, b, d, e) => {
      const u = b.map((v, i) => v - a[i]), v = d.map((w, i) => w - a[i]);
      let n = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
      const l = Math.hypot(...n) || 1, out = n.reduce((t, w, i) => t + w * (a[i] + e[i] - 2 * c[i]), 0) < 0 ? -1 : 1;
      n = n.map((w) => (w * out) / l);
      quad(...[a, b, d, e].map((p) => put(p[0], p[1], p[2], n, 0, along, kind, who)));
    };
    for (let i = 0; i < 4; i++) { const j = (i + 1) % 4; face(foot[i], foot[j], top[i], top[j]); }
    face(top[0], top[1], top[3], top[2]);
  }
  /** Four corners round a place on a line, `along` and `across` its half sizes. */
  function outline(line, s, t, up, along, across) {
    const p = line.point(s);
    return [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([i, j]) => [p.x + p.dx * i * along - p.dy * (t + j * across), up, p.y + p.dy * i * along + p.dx * (t + j * across)]);
  }
  /** A square bar between two places, each [along, across, up]. */
  function bar(line, a, b, half, kind, who) {
    const ends = [a, b].map(([s, t, up]) => { const p = line.point(s); return [p.x - p.dy * t, up, p.y + p.dx * t]; });
    const d = ends[1].map((v, i) => v - ends[0][i]), l = Math.hypot(...d), z = d.map((v) => v / l);
    const flat = Math.abs(z[1]) > 0.95 ? [1, 0, 0] : [0, 1, 0];
    let x = [flat[1] * z[2] - flat[2] * z[1], flat[2] * z[0] - flat[0] * z[2], flat[0] * z[1] - flat[1] * z[0]];
    const m = Math.hypot(...x); x = x.map((v) => v / m);
    const y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
    solid(...ends.map((e) => [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(([i, j]) => e.map((v, k) => v + half * (i * x[k] + j * y[k])))), a[0] - line.mid, kind, who);
  }
  /** A round body at a place on a line: `rings` are [radius, up] from the foot. */
  function turned(line, s, t, rings, sides, kind, who) {
    const p = line.point(s), x = p.x - p.dy * t, y = p.y + p.dx * t;
    const ring = ([r, up], n) => Array.from({ length: sides + 1 }, (_, i) => { const w = (2 * Math.PI * i) / sides, c = Math.cos(w), d = Math.sin(w); return put(x + r * c, up, y + r * d, [c * n[0], n[1], d * n[0]], 0, s - line.mid, kind, who); });
    for (let k = 1; k < rings.length; k++) {
      const a = rings[k - 1], b = rings[k], l = Math.hypot(b[0] - a[0], b[1] - a[1]), n = [(b[1] - a[1]) / l, (a[0] - b[0]) / l], u = ring(a, n), v = ring(b, n);
      for (let i = 0; i < sides; i++) quad(u[i], u[i + 1], v[i], v[i + 1]);
    }
  }
  /** Street lamps along a line: `rows` are [across, of the lamp itself across]. */
  function lights(line, height, from, to, rows, who) {
    for (let k = Math.ceil((from - line.mid) / LAMPS); line.mid + k * LAMPS <= to; k++) {
      const s = line.mid + k * LAMPS, h = height(s), p = line.point(s);
      for (const [t, arm] of rows) {
        block(line, s, 0.09, t - 0.09, t + 0.09, h, h + 9, METAL, who);
        if (Math.abs(arm - t) > 0.3) block(line, s, 0.08, Math.min(t, arm), Math.max(t, arm), h + 8.9, h + 9.05, METAL, who);
        lamps.push((p.x - p.dy * arm) / side - 0.5, (h + 8.7) / side, (p.y + p.dx * arm) / side - 0.5);
      }
    }
  }
  /** A cable between two places, each [along, across, up]: four corners of place (3), way (3) and side. */
  function stay(line, a, b) {
    const [p, q] = [a, b].map(([s, t, up]) => { const o = line.point(s); return [(o.x - o.dy * t) / side - 0.5, up / side, (o.y + o.dx * t) / side - 0.5]; });
    const d = q.map((v, i) => v - p[i]), l = Math.hypot(...d), z = d.map((v) => v / l);
    for (const [e, w] of [[p, -1], [p, 1], [q, -1], [q, -1], [p, 1], [q, 1]]) stays.push(...e, ...z, w);
  }
  /**
   * A fan of `n` cables from a pylon at `s` to the deck on one side (`way` -1 or 1): fixed to the
   * deck `t` across, from `near` to `far` from the pylon, and to the pylon `u` across, from `low` to `high`.
   */
  function fan(line, s, way, n, [t, near, far], [u, low, high], height) {
    for (let k = 0; k < n; k++) { const f = k / (n - 1), d = s + way * (near + (far - near) * f); stay(line, [d, t, height(d)], [s + way, u, low + (high - low) * f]); }
  }
  /**
   * A tower at a place [x, y]: `plan` is the outline of one storey, [a, b] in units of its half
   * width and turned by `turn`, and `rings` are [half width, up, kind] from the foot, the kind being
   * that of what leads up to the ring.
   */
  function loft([x, y], turn, plan, rings, who) {
    const c = Math.cos(turn), d = Math.sin(turn), n = plan.length, at = ([a, b], r) => [x + (a * c - b * d) * r, y + (a * d + b * c) * r];
    for (let k = 1; k < rings.length; k++) {
      const [r0, u0] = rings[k - 1], [r1, u1, kind] = rings[k];
      for (let i = 0, along = 0; i < n; i++) {
        const j = (i + 1) % n, e = [plan[j][0] - plan[i][0], plan[j][1] - plan[i][1]], l = Math.hypot(...e), o = [e[1] / l, -e[0] / l];
        const lean = (r0 - r1) * (plan[i][0] * o[0] + plan[i][1] * o[1]), m = Math.hypot(u1 - u0, lean) || 1, f = (u1 - u0) / m;
        const w = [(o[0] * c - o[1] * d) * f, lean / m, (o[0] * d + o[1] * c) * f], a = along, b = (along += l * Math.max(r0, r1));
        quad(...[[i, r0, u0, a], [j, r0, u0, b], [i, r1, u1, a], [j, r1, u1, b]].map(([q, r, u, t]) => { const p = at(plan[q], r); return put(p[0], u, p[1], w, t, f ? u : r, kind, who); }));
      }
    }
  }
  /** A flat face across a line at `s`, from corners [across, up], looking `way` along it. */
  function gable(line, s, way, corners, kind, who) {
    const p = line.point(s), v = corners.map(([t, u]) => put(p.x - p.dy * t, u, p.y + p.dx * t, [p.dx * way, 0, p.dy * way], t, u, kind, who));
    for (let i = 2; i < v.length; i++) I.push(v[0], v[i - 1], v[i]);
  }
  const done = (about) => ({ V: new Float32Array(V), I: new Uint32Array(I), lamps: new Float32Array(lamps), stays: new Float32Array(stays), about });
  return { sweep, block, solid, outline, bar, turned, lights, stay, fan, loft, gable, stops, done };
}
