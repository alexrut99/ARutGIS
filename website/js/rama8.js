// Rama VIII Bridge and its neighbours for the 3D city: Phra Pin-klao and Krung Thon bridges, the
// raised roads between them and the MRT Blue Line. Where they run is from the map data; the
// bridges' main sizes are published ones and the rest is estimated: ../img/3d/README.md.
import { path, girder, slope, CONCRETE, GOLD, LIT, STEEL } from "./spans.js";
import { scene, deck, ROUGH } from "./roads.js";

const RAMA8 = 65001, PINKLAO = 65002, KRUNGTHON = 65003, RAIL = 65004, ROADS = 65010; // when tapped
const PYLON = 175, SPAN = 300; // the pylon is this far from the west end, and the river span beyond it
const DECK = 12.6; // the raised roads' height, which leaves 10.4 m under Rama VIII Bridge

export async function make(side) {
  const kit = await scene(side, "rama8", RAIL, ROADS), { main, sweep, block, solid, outline, bar, turned, lights, stay, stops } = kit;

  rama8(); pinklao(); krungthon();

  function rama8() {
    const line = path(main.rama8), who = RAMA8, half = 14.6, end = PYLON + SPAN;
    const height = (s) => DECK + 0.9 * Math.sin(Math.PI * Math.max(0, (s - PYLON) / SPAN));
    sweep(line, stops(line, 6), (s) => {
      const h = height(s), river = s >= PYLON - 0.1;
      return deck(h, half, 5.3, 4, 0.6, river ? [[half, h - 0.6], [9.5, h - 2.2], [9.4, h - 2.2]] : [[half, h - 0.6], [5.5, h - 1.4], [4.6, h - 3]]);
    }, who);
    for (const s of [2, 50, 100, end - 2]) for (const t of [-5, 5]) block(line, s, 1.2, t - 1.5, t + 1.5, 0, height(s) - 2, CONCRETE, who);
    // The pylon: two legs that meet above the road, a mast, and a golden lotus bud on top.
    const LEG = 20.5, MEET = 86, across = (u) => 2.1 + (LEG - 2.1) * (1 - u / MEET);
    for (const w of [-1, 1]) {
      const at = (u, a, b) => outline(line, PYLON, w * across(u), u, a, b);
      solid(at(0, 3.2, 2.3), at(MEET, 2.5, 2.1), 0, LIT, who);
      for (const u of [40, 47, 54]) solid(at(u, 3.1, 2.5), at(u + 2.4, 3.1, 2.5), 0, GOLD, who);
      turned(line, PYLON, w * across(4), [[6.2, 0], [6.2, 5], [4.6, 9], [0, 9.1]], 8, LIT, who);
    }
    solid(outline(line, PYLON, 0, 7, 1.8, LEG - 2), outline(line, PYLON, 0, DECK - 2.4, 1.8, LEG - 2.5), 0, CONCRETE, who);
    solid(outline(line, PYLON, 0, MEET - 3, 2.6, 4.2), outline(line, PYLON, 0, 149, 1.9, 1.9), 0, LIT, who);
    turned(line, PYLON, 0, [[1.9, 147], [3.1, 149], [3.5, 151], [3.1, 153.5], [1.7, 156], [0.6, 158], [0, 160]], 12, GOLD, who);
    // 28 pairs of cables over the river and 28 in one row behind.
    for (let k = 0; k < 28; k++) {
      const f = k / 27, up = 92 + 53 * f, s = PYLON + 14 + 274 * f;
      for (const w of [-1, 1]) stay(line, [s, w * 9.3, height(s)], [PYLON + 1.9, w * 0.9, up]);
      const b = PYLON - 14 - 58 * f; stay(line, [b, 0, height(b) + 0.5], [PYLON - 1.9, 0, up]);
    }
    lights(line, height, 0, end, [[-14.4, -9.8], [14.4, 9.8]], who);
  }

  function pinklao() {
    // 83 + 110 + 83 m over the river, 26.6 m wide, 11.5 m clear.
    const line = path(main.pinklao, 1592), who = PINKLAO, half = 13.3;
    const height = (s) => 0.15 + 13.9 * slope(Math.min(s / line.mid, (line.long - s) / (line.long - line.mid)) * 1.15);
    const depth = (s) => girder(s - line.mid, 55, 138, 2.5, 5.5, 2);
    sweep(line, stops(line, 6), (s) => {
      const h = height(s), d = depth(s), solidly = h - d < 2.5;
      return deck(h, half, 2.5, 6, 0.4, solidly ? [[half, 0], [half, 0], [half, 0]] : [[half, h - 0.5], [8.5, h - 1.1], [7.6, h - d]]);
    }, who);
    for (const way of [-1, 1]) {
      const s = line.mid + way * 55, top = height(s) - 5.3;
      block(line, s, 1.6, -7.6, 7.6, 0, top, CONCRETE, who); block(line, s, 4.5, -11, 11, 0, 2.2, CONCRETE, who);
      for (let d = 138; line.mid + way * d > 0 && line.mid + way * d < line.long; d += 30) {
        const p = line.mid + way * d, u = height(p) - depth(p) + 0.1;
        if (u > 2.6) for (const t of [-5, 5]) block(line, p, 0.8, t - 1.4, t + 1.4, 0, u, CONCRETE, who);
      }
    }
    lights(line, height, 0, line.long, [[-13.1, -9.6], [13.1, 9.6]], who);
  }

  function krungthon() {
    // Six steel trusses, 366 m together, 7.5 m clear, with a footway outside on both sides.
    const line = path(main.krungthon, 2832), who = KRUNGTHON, half = 10.2, reach = 183.1, each = (2 * reach) / 6, ramp = 141;
    const height = (s) => 0.15 + 8.9 * slope((reach + ramp - Math.abs(s - line.mid)) / ramp);
    sweep(line, stops(line, 6), (s) => {
      const h = height(s), low = h < 3.4;
      return deck(h, half, 2.5, 4, 0, low ? [[half, 0], [half, 0]] : [[half, h - 0.5], [7.4, h - 1.5]]);
    }, who);
    const n = 8, wide = 7.1;
    for (let i = 0; i < 6; i++) {
      const from = line.mid - reach + i * each, at = (k) => from + 0.6 + ((each - 1.2) * k) / n;
      const top = (k) => 9.05 + 5 + 4.2 * (1 - ((2 * k) / n - 1) ** 2);
      for (const w of [-wide, wide]) for (let k = 0; k <= n; k++) {
        bar(line, [at(k), w, 9], [at(k), w, top(k)], k % n ? 0.16 : 0.26, STEEL, who);
        if (k < n) { bar(line, [at(k), w, top(k)], [at(k + 1), w, top(k + 1)], 0.28, STEEL, who); bar(line, k < n / 2 ? [at(k), w, top(k)] : [at(k), w, 9.1], k < n / 2 ? [at(k + 1), w, 9.1] : [at(k + 1), w, top(k + 1)], 0.16, STEEL, who); }
      }
      for (let k = 0; k <= n; k++) bar(line, [at(k), -wide, top(k)], [at(k), wide, top(k)], 0.18, STEEL, who);
    }
    for (let i = 0; i <= 6; i++) { const s = line.mid - reach + i * each; block(line, s, 1.1, -8, 8, 0, height(s) - 1.4, CONCRETE, who); block(line, s, 2.6, -9.5, 9.5, 0, 1.6, CONCRETE, who); }
    for (const way of [-1, 1]) for (let d = reach + 25; d < reach + ramp; d += 25) { const s = line.mid + way * d, u = height(s) - 1.4; if (u > 2) block(line, s, 0.6, -6, 6, 0, u, CONCRETE, who); }
    lights(line, height, 0, line.long, [[-10, -8.4], [10, 8.4]], who);
  }

  return kit.done([
    [RAMA8, "สะพานพระราม 8", "เสาสูง 160 ม. ช่วงข้ามแม่น้ำ 300 ม.", "สายเคเบิล 84 เส้น"],
    [PINKLAO, "สะพานสมเด็จพระปิ่นเกล้า", "ช่วงข้ามแม่น้ำ 83 + 110 + 83 ม.", "ใต้สะพานสูงพ้นน้ำ 11.5 ม."],
    [KRUNGTHON, "สะพานกรุงธน (ซังฮี้)", "โครงเหล็ก 6 ช่วง ยาว 366 ม.", "ใต้สะพานสูงพ้นน้ำ 7.5 ม."],
    [RAIL, "รถไฟฟ้ามหานคร สายสีน้ำเงิน", ROUGH],
  ]);
}
