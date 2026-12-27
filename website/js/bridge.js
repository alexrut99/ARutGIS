// Taksin Bridge and the BTS Silom Line for the 3D city: where they run is from the map data, the
// spans, widths and clearance are the bridge's published ones, the rest is estimated.
// Which is which: ../img/3d/README.md. Lengths are metres from the city's north-west corner.

// Centre lines, x to the east and y to the south in turn, from west to east.
const NORTH = [115,2901.9,173.4,2914.1,232.1,2927.6,347.3,2955.3,570.5,3009.6,862.3,3078.8,1060.5,3129.2,1241.1,3179.1,1252.8,3181.6];
const SOUTH = [109.3,2927.2,155.4,2936.4,199.2,2946,276.8,2964.4,299.2,2969.4,819.3,3095.2,857,3104.1,1231.1,3200.9,1240.8,3202.8,1250.6,3203.4];
const RAIL = [0,2899.6,53.2,2906.3,110.8,2915.2,155.9,2923.7,211,2935.6,771.6,3070,801.8,3075.3,1005.4,3126.9,1135.3,3161.1,1171.8,3173.3,1227.5,3188.1,1253.7,3191.3,1266.8,3191.6,1289.5,3190,1313.7,3185.2,1373.1,3169.7,1428.6,3153.6,1586.6,3105.2,1864.9,3018.5,1979.3,2983.9,2300.8,2884,2468,2832.8,2504.9,2824.6,2575.4,2815.4,2586.7,2812.6,2596.5,2809.6,2607.1,2805.2,2617.3,2799.2,2627.9,2790.8,2637,2781.8,2643.6,2773.9,2649.5,2764,2655.2,2751,2658.4,2740.2,2660.6,2727.3,2660.5,2713.6,2659.7,2705.3,2657.6,2695.7,2653.5,2683.6,2620.8,2623.2,2553.9,2493.9,2541,2470.9,2526,2448.4,2512.6,2431.3,2494.4,2412.1,2476.5,2391.9,2469.4,2381.3,2464.6,2372.2,2460.1,2359.3,2457.7,2349.4,2456.2,2337.6,2455.9,2327.6,2458.1,2310.6,2463,2295.4,2470.3,2281.2,2480.6,2267.2,2487.8,2260.1,2501.2,2249.8,2511.1,2244.3,2519.4,2240.6,2543.9,2232.8,2580.2,2223.4,2594.2,2218.4,3186,1997.9,3277.5,1962.9,3295.9,1954.7,3305.8,1948.3,3314.5,1941.4,3322.2,1934.1,3332.5,1921.3,3372.8,1863.3,3389.4,1837.5,3403.2,1813.2,3414.6,1789.9,3422.7,1771,3481.1,1611.5,3581.3,1345.7,3590.1,1318.9,3600.4,1282.3,3604.9,1256.2,3620.8,1148.3,3665.4,828.7,3708.5,530.6,3713,511.6,3724.6,474.7,3726.7,463.9,3726.5,455.8,3725.6,449.8,3721.8,439.1,3718.8,434.4,3711.5,426.4,3703.6,421.2,3695.1,418.3,3682.8,416.2,3669.6,414.9,3638.4,413.2,3498.7,389.3,3449.1,382.4,3348.9,365.4,3314.9,356.2,3229,342.1,2926.8,289.4];

export const BRIDGE = 65001, TRAIN = 65002; // their numbers when tapped; no building has these
export const LAMPS = 28; // metres between street lamps
const MID = 712; // how far east the middle of the river is
const HALF = 6.425, WALK = 1.6, WALL = 0.3; // half a carriageway's bridge, its footway and parapet
const APART = 1.5; // the map draws the two sides this much closer than the 15 m they stand apart
const PIER = 46, BANK = 112; // from the middle to the river piers and to the banks: 66 + 92 + 66 m
const TOP = 14.8, SLIM = 2.8; // deck over mid-river, and its depth there: 12 m clear below

const S = (v) => { const t = Math.min(1, Math.max(0, v)); return t * t * (3 - 2 * t); };

/** A line that can be asked for the point and the direction at any distance along it. */
function path(flat, shift) {
  const p = [], at = [0];
  for (let i = 0; i < flat.length; i += 2) p.push([flat[i], flat[i + 1]]);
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
  let mid = 0; while (raw(mid)[0] < MID) mid += 0.5;
  return { long, mid, point };
}

/** The girder is deepest over the river piers and slimmest between them. */
function girder(d, slim, deep, land) {
  const a = Math.abs(d);
  if (a >= BANK) return land;
  if (a <= PIER) return slim + (deep - slim) * (a / PIER) ** 2;
  return deep + (land - deep) * (1 - (1 - (a - PIER) / (BANK - PIER)) ** 2);
}

/**
 * Builds everything. Each corner is ten numbers: place (3), facing (3), metres across and along
 * from the middle, what it is made of (0 concrete, 1 road, 2 footway, 3 track, 4 metal) and whose
 * it is. `lamps` has the place of each street lamp.
 */
export function bridge(side) {
  const V = [], I = [], lamps = [];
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
  /** Calls back for each pier: those of the river, then one every `gap` metres to the ends. */
  function piers(line, gap, f) {
    for (const way of [-1, 1]) {
      f(line.mid + way * PIER, true);
      for (let d = BANK; line.mid + way * d > 1 && line.mid + way * d < line.long - 1; d += gap) f(line.mid + way * d, false);
    }
  }

  for (const [flat, out] of [[NORTH, -1], [SOUTH, 1]]) {
    const line = path(flat, out * APART), w = HALF;
    const height = (s) => 0.15 + (TOP - 0.15) * S(s < line.mid ? s / line.mid : (line.long - s) / (line.long - line.mid));
    const depth = (s) => girder(s - line.mid, SLIM, 5, 2);
    sweep(line, stops(line, 6), (s) => {
      const h = height(s), full = h - depth(s) < 2.5, low = full ? 0 : h - depth(s), edge = full ? 0 : h - 0.4, box = full ? w : 3.1, hip = full ? 0 : h - 0.9, up = h + 1.05;
      const kerb = w - WALL - WALK, a = -w + WALL, b = w - WALL;
      return [
        out < 0 ? [a, h + 0.2, -kerb, h + 0.2, 2] : [a, h, kerb, h, 1, (a + kerb) / 2], out < 0 ? [-kerb, h, b, h, 1, (b - kerb) / 2] : [kerb, h + 0.2, b, h + 0.2, 2],
        [a, up, a, h, 0], [-w, up, a, up, 0], [-w, edge, -w, up, 0], [b, h, b, up, 0], [b, up, w, up, 0], [w, up, w, edge, 0],
        [-box - 0.5, hip, -w, edge, 0], [w, edge, box + 0.5, hip, 0], [-box, low, -box - 0.5, hip, 0], [box + 0.5, hip, box, low, 0], [box, low, -box, low, 0],
      ];
    }, BRIDGE);
    piers(line, 33, (s, wet) => {
      const top = height(s) - depth(s) + 0.1;
      if (wet) { block(line, s, 1.4, -3.4, 3.4, 0, top, 0, BRIDGE); block(line, s, 4, -6.8, 6.8, 0, 2.2, 0, BRIDGE); }
      else if (top > 2.6) block(line, s, 0.8, -2.6, 2.6, 0, top, 0, BRIDGE);
    });
    for (let k = Math.ceil(-line.mid / LAMPS); k * LAMPS < line.long - line.mid; k++) {
      const s = line.mid + k * LAMPS; if (s < 0) continue;
      const h = height(s), t = out * (w - WALL / 2), arm = out * (w - 2.6), p = line.point(s);
      block(line, s, 0.09, t - 0.09, t + 0.09, h + 1, h + 9, 4, BRIDGE);
      block(line, s, 0.08, Math.min(t, arm), Math.max(t, arm), h + 8.9, h + 9.05, 4, BRIDGE);
      lamps.push((p.x - p.dy * arm) / side - 0.5, (h + 8.7) / side, (p.y + p.dx * arm) / side - 0.5);
    }
  }

  const line = path(RAIL, 0), w = 4.3;
  const height = (s) => 13 + 3 * (1 - S((Math.abs(s - line.mid) - BANK) / 200));
  const depth = (s) => girder(s - line.mid, 2.4, 4.2, 2);
  sweep(line, stops(line, 9), (s) => {
    const h = height(s), low = h - depth(s), up = h + 1.1, a = w - 0.25;
    return [
      [-a, h, a, h, 3], [-a, up, -a, h, 0], [-w, up, -a, up, 0], [-w, h - 0.3, -w, up, 0], [a, h, a, up, 0], [a, up, w, up, 0], [w, up, w, h - 0.3, 0],
      [-2.4, h - 0.8, -w, h - 0.3, 0], [w, h - 0.3, 2.4, h - 0.8, 0], [-1.9, low, -2.4, h - 0.8, 0], [2.4, h - 0.8, 1.9, low, 0], [1.9, low, -1.9, low, 0],
    ];
  }, TRAIN);
  piers(line, 32, (s, wet) => {
    const top = height(s) - depth(s) + 0.1;
    if (wet) { block(line, s, 1.3, -2, 2, 0, top, 0, TRAIN); block(line, s, 4, -4, 4, 0, 2.2, 0, TRAIN); }
    else { block(line, s, 0.9, -0.9, 0.9, 0, top, 0, TRAIN); block(line, s, 1, -2, 2, top - 1.4, top, 0, TRAIN); }
  });
  return { V: new Float32Array(V), I: new Uint32Array(I), lamps: new Float32Array(lamps) };
}
