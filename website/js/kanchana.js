// Kanchanaphisek Bridge and the ring road for the 3D city. Which sizes are published and which
// estimated: ../img/3d/README.md.
import { path, CONCRETE, GOLD, LIT } from "./spans.js";
import { scene, deck } from "./roads.js";

const KANCHANA = 65001, ROADS = 65010; // when tapped

export async function make(side) {
  const kit = await scene(side, "kanchana", 0, ROADS), { sweep, block, solid, outline, turned, lights, fan, stops } = kit;
  const line = path(kit.main.kanchana), who = KANCHANA, half = 18.35, top = 55.65, tall = 187.6;
  const height = (s) => top + 1.2 * Math.sin((Math.PI * s) / line.long);
  sweep(line, stops(line, 8), (s) => { const h = height(s); return deck(h, half, 0, 6, 0.8, [[half, h - 0.6], [half - 2, h - 3.2], [half - 2.1, h - 3.2]]); }, who);
  lights(line, height, 0, line.long, [[-half + 0.15, -half + 2.6], [half - 0.15, half - 2.6]], who);
  for (const way of [-1, 1]) {
    const s = line.long / 2 + way * 250, foot = 33, meet = 152, across = (u) => 2.4 + (foot - 2.4) * (1 - u / meet);
    // An A of two straight legs, tied below the deck and higher up, with gold on its top.
    for (const w of [-1, 1]) {
      solid(outline(line, s, w * foot, 0, 4, 2.8), outline(line, s, w * 2.4, meet, 2.8, 2.2), 0, LIT, who);
      for (const [far, out] of [[245, -way], [214, way]]) fan(line, s, out, 21, [w * (half - 0.6), 16, far], [w * 1.4, 112, 160], height);
    }
    for (const [u, thick] of [[top - 8, 4], [104, 3]]) solid(outline(line, s, 0, u, 2, across(u)), outline(line, s, 0, u + thick, 2, across(u + thick)), 0, LIT, who);
    solid(outline(line, s, 0, meet - 4, 2.9, 4.4), outline(line, s, 0, 166, 2.2, 2.2), 0, LIT, who);
    turned(line, s, 0, [[2.3, 165], [3.6, 167], [3.2, 171], [1.9, 175], [2.4, 177], [1.9, 179], [0.8, 181], [0, tall]], 10, GOLD, who);
    block(line, s, 10, -37, 37, 0, 3, CONCRETE, who);
    for (const d of [74, 148, 219]) for (const t of [-10, 10]) block(line, s + way * d, 1.6, t - 2, t + 2, 0, height(s + way * d) - 3, CONCRETE, who);
  }
  return kit.done([[KANCHANA, "สะพานกาญจนาภิเษก", "ช่วงข้ามแม่น้ำ 500 ม. เสาสูง 187.6 ม.", "ใต้สะพานสูงพ้นน้ำ 52 ม. สายเคเบิล 168 เส้น"]]);
}
