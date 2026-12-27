// Memorial Bridge (Saphan Phut) and Phra Pok Klao Bridge with the garden between its two sides, for
// the 3D city. Which sizes are published and which estimated: ../img/3d/README.md.
import { path, girder, slope, CONCRETE, FOOT, STEEL, GREEN } from "./spans.js";
import { scene, deck, ROUGH } from "./roads.js";
import { temples } from "./temples.js";

const PHUT = 65001, POKKLAO = 65002, GARDEN = 65003, RAIL = 65004, ROADS = 65010; // when tapped

export async function make(side) {
  const kit = await scene(side, "phut", RAIL, ROADS), { main, sweep, block, bar, lights, stops } = kit;
  memorial(); pokklao();

  function memorial() {
    // Three steel spans, 229.76 m together and 16.68 m wide, 7.3 m clear; the middle one used to open.
    const line = path(main.phut, [2155, 2446]), who = PHUT, half = 8.34, reach = 114.9, pier = 39, wide = 5.7;
    const height = (s) => { const d = s - line.mid, end = d < 0 ? line.mid : line.long - line.mid; return 0.15 + 8.9 * slope((end - Math.abs(d)) / (end - reach)); };
    sweep(line, stops(line, 5), (s) => { const h = height(s), low = h < 3.2; return deck(h, half, 2.3, 3, 0, low ? [[half, 0], [half, 0]] : [[half, h - 0.5], [wide, h - 1.5]]); }, who);
    // The trusses stand highest over the two piers in the river.
    const above = (d) => { const a = Math.abs(d); return 9.05 + (a < pier ? 4.6 + 5 * (a / pier) ** 2 : 3.4 + 6.2 * (1 - (a - pier) / (reach - pier)) ** 1.4); };
    const joint = []; for (let i = 0; i <= 10; i++) joint.push(-reach + ((reach - pier) * i) / 10); for (let i = 1; i < 10; i++) joint.push(-pier + (2 * pier * i) / 10); for (let i = 0; i <= 10; i++) joint.push(pier + ((reach - pier) * i) / 10);
    joint.forEach((d, i) => {
      const s = line.mid + d, next = joint[i + 1];
      for (const w of [-wide, wide]) {
        bar(line, [s, w, 9], [s, w, above(d)], 0.24, STEEL, who);
        if (next === undefined) continue;
        bar(line, [s, w, above(d)], [line.mid + next, w, above(next)], 0.4, STEEL, who);
        const [a, b] = i % 2 ? [above(d), 9.1] : [9.1, above(next)]; bar(line, [s, w, a], [line.mid + next, w, b], 0.24, STEEL, who);
      }
      if (above(d) > 14.6) bar(line, [s, -wide, above(d)], [s, wide, above(d)], 0.28, STEEL, who);
    });
    for (const d of [-reach, -pier, pier, reach]) {
      const wet = Math.abs(d) === pier; block(line, line.mid + d, wet ? 2.6 : 1.8, -8.6, 8.6, 0, 7.6, CONCRETE, who);
      for (const w of [-1, 1]) block(line, line.mid + d, 1.6, Math.min(w * 8.5, w * 11), Math.max(w * 8.5, w * 11), 0, wet ? 14 : 12.4, CONCRETE, who);
    }
    for (const way of [-1, 1]) for (let d = reach + 20; line.mid + way * d > 0 && line.mid + way * d < line.long; d += 20) { const s = line.mid + way * d, u = height(s) - 1.4; if (u > 2) block(line, s, 0.6, -5.5, 5.5, 0, u, CONCRETE, who); }
    lights(line, height, 0, line.long, [[-8.1, -6.9], [8.1, 6.9]], who);
  }

  function pokklao() {
    // Two bridges 15 m apart, each 13.2 m wide, with 56 + 100 + 56 m over the river, 8.9 m clear.
    const half = 6.6, middle = [2256, 2480], rise = (line) => (s) => { const d = s - line.mid, end = d < 0 ? line.mid : line.long - line.mid; return 0.15 + 11.2 * slope((end - Math.abs(d)) / (end - 40)); };
    for (const out of [-1, 1]) {
      const line = path(main.pokklao, middle, out * 14.1), who = POKKLAO, height = rise(line), depth = (s) => girder(s - line.mid, 50, 106, 2.3, 4.8, 1.9);
      sweep(line, stops(line, 6), (s) => { const h = height(s), d = depth(s), full = h - d < 2; return deck(h, half, 1.5, 3, 0, full ? [[half, 0], [half, 0], [half, 0]] : [[half, h - 0.4], [3.4, h - 0.9], [3, h - d]]); }, who);
      for (const way of [-1, 1]) {
        const s = line.mid + way * 50; block(line, s, 1.4, -3.4, 3.4, 0, height(s) - 4.6, CONCRETE, who); block(line, s, 4, -6.8, 6.8, 0, 2, CONCRETE, who);
        for (let d = 106; line.mid + way * d > 0 && line.mid + way * d < line.long; d += 30) { const p = line.mid + way * d, u = height(p) - depth(p) + 0.1; if (u > 2.4) block(line, p, 0.8, -2.4, 2.4, 0, u, CONCRETE, who); }
      }
      lights(line, height, 0, line.long, [[out * 6.45, out * 4.2]], who);
    }
    // The garden on what was built for a railway in the gap.
    const line = path(main.pokklao, middle), top = 10.6, who = GARDEN, from = line.mid - 135, to = line.mid + 135, at = []; for (let s = from; s <= to; s += 6) at.push(s);
    sweep(line, at, () => [[-4.2, top, -1.3, top, GREEN], [-1.3, top, 1.3, top, FOOT], [1.3, top, 4.2, top, GREEN], [-4.2, top + 1, -4.2, top, CONCRETE], [-4.4, top - 1.6, -4.4, top + 1, CONCRETE], [4.2, top, 4.2, top + 1, CONCRETE], [4.4, top + 1, 4.4, top - 1.6, CONCRETE], [4.4, top - 1.6, -4.4, top - 1.6, CONCRETE]], who);
    for (const d of [-106, -50, 50, 106]) block(line, line.mid + d, 1.3, -2, 2, 0, top - 1.5, CONCRETE, who);
  }
  const old = await temples(kit);
  return kit.done([
    ...old,
    [PHUT, "สะพานพระพุทธยอดฟ้า (สะพานพุทธ)", "โครงเหล็กยาว 229.76 ม. กว้าง 16.68 ม.", "ใต้สะพานสูงพ้นน้ำ 7.3 ม."],
    [POKKLAO, "สะพานพระปกเกล้า", "ช่วงข้ามแม่น้ำ 56 + 100 + 56 ม.", "ใต้สะพานสูงพ้นน้ำ 8.9 ม."],
    [GARDEN, "สวนลอยฟ้าเจ้าพระยา", ROUGH], [RAIL, "ทางรถไฟฟ้า", ROUGH],
  ]);
}
