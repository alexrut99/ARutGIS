// What the scenes with big bridges share: a deck's cross-section, and the raised roads and railways
// of img/3d/<scene>-roads.json with their piers and lamps.
import { workshop, path, road, LANE, CONCRETE, FOOT, TRACK } from "./spans.js";

export const ROUGH = "แนวจากข้อมูลจริง ความสูงเป็นค่าประมาณ";

/** Heights read off a list of [along, up]. */
const profile = (list) => (s) => {
  let i = 1; while (i < list.length - 1 && list[i][0] < s) i++;
  const [a, b] = [list[i - 1], list[i]];
  return a[1] + (b[1] - a[1]) * Math.min(1, Math.max(0, (s - a[0]) / (b[0] - a[0] || 1)));
};

/**
 * A deck from edge to edge with a footway on both sides. `under` is the outline below it, from the
 * edge inwards as [across, up]; it needs as many points all along a line.
 */
export function deck(h, half, walk, lanes, split, under) {
  const b = half - 0.3, kerb = b - walk, up = h + 1.05, top = [];
  if (split) top.push([-kerb, h, -split, h, road(lanes / 2), -(kerb + split) / 2], [split, h, kerb, h, road(lanes / 2), (kerb + split) / 2], [-split, h, -split, h + 0.5, 0], [-split, h + 0.5, split, h + 0.5, 0], [split, h + 0.5, split, h, 0]);
  else top.push([-kerb, h, kerb, h, road(lanes)]);
  if (walk) top.push([-b, h + 0.2, -kerb, h + 0.2, FOOT], [kerb, h + 0.2, b, h + 0.2, FOOT]);
  for (const w of [-1, 1]) top.push([w * b, h, w * b, up, 0], [w * b, up, w * half, up, 0], [w * half, up, w * half, under[0][1], 0]);
  let last = [half, under[0][1]];
  for (const [t, u] of under.slice(1)) { top.push([last[0], last[1], t, u, 0], [-t, u, -last[0], last[1], 0]); last = [t, u]; }
  top.push([last[0], last[1], -last[0], last[1], 0]);
  return top.map((f) => (f[0] < 0 && f[2] < 0 && f[0] === f[2] ? [f[2], f[3], f[0], f[1], f[4]] : f));
}

/**
 * Fetches a scene's roads and builds them. `rail` and `first` are the numbers a railway and the
 * first named road go by when tapped. Gives the workshop, with the big bridges' centre lines as `main`.
 */
export async function scene(side, file, rail, first) {
  const r = await fetch(`img/3d/${file}-roads.json`); if (!r.ok) throw new Error("can't load the raised roads");
  const data = await r.json(), kit = workshop(side), { sweep, block, lights, stops } = kit;

  /** A raised road or railway: [name, lanes, then x, y and height of each point]. */
  function raised([, lanes, ...flat], who, track) {
    const xy = [], ups = []; let s = 0;
    for (let i = 0; i < flat.length; i += 3) { if (i) s += Math.hypot(flat[i] - flat[i - 3], flat[i + 1] - flat[i - 2]); xy.push(flat[i], flat[i + 1]); ups.push([s, flat[i + 2]]); }
    const line = path(xy), height = profile(ups), half = track ? 4.3 : (lanes * LANE) / 2 + 0.9;
    sweep(line, stops(line, 9), (p) => {
      const h = height(p), low = h < 3.4, b = half - 0.3;
      const list = deck(h, half, 0, lanes, 0, low ? [[half, 0], [half, 0], [half, 0]] : [[half, h - 0.4], [half * 0.55, h - 0.9], [half * 0.45, h - 2]]);
      if (track) list[0] = [-b, h, b, h, TRACK];
      return list;
    }, who);
    for (let p = 16; p < line.long; p += 32) { const u = height(p) - 1.9; if (u > 2) block(line, p, 0.8, -Math.min(1.6, half * 0.4), Math.min(1.6, half * 0.4), 0, u, CONCRETE, who); }
    if (!track) lights(line, height, 0, line.long, [[half - 0.15, half - 2]], who);
  }
  for (const r of data.roads) raised(r, first + r[0]);
  for (const r of data.rails) raised(r, rail, true);
  const named = data.names.map((name, i) => [first + i, name || "ทางยกระดับ", ROUGH]);
  return { ...kit, main: data.main, done: (about) => kit.done([...about, ...named]) };
}
