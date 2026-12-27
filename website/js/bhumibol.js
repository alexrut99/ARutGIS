// Bhumibol 1 and 2 with the interchange between them, and Rama IX and Thotsamarachan bridges, for
// the 3D city. Which sizes are published and which estimated: ../img/3d/README.md.
import { path, CONCRETE, GOLD, LIT, YELLOW } from "./spans.js";
import { scene, deck } from "./roads.js";

const BHUMIBOL1 = 65001, BHUMIBOL2 = 65002, RAMA9 = 65003, RAMA10 = 65004, ROADS = 65010; // when tapped

export async function make(side) {
  const kit = await scene(side, "bhumibol", 0, ROADS), { main, sweep, block, solid, outline, turned, lights, fan, stops } = kit;

  /** A deck held by cables, level but for a slight rise to mid-river. */
  function hung(line, top, half, lanes, thick, who) {
    const height = (s) => top + 1.2 * Math.sin((Math.PI * s) / line.long);
    sweep(line, stops(line, 8), (s) => { const h = height(s); return deck(h, half, 0, lanes, 0.8, [[half, h - 0.8], [half * 0.62, h - thick], [half * 0.6, h - thick]]); }, who);
    lights(line, height, 0, line.long, [[-half + 0.15, -half + 2.6], [half - 0.15, half - 2.6]], who);
    return height;
  }

  // Bhumibol: legs that lean out from the foot to the deck and in again above it, and a golden spire.
  function bhumibol(flat, span, tall, cables, who) {
    const line = path(flat), top = 52.15, half = 16.5, height = hung(line, top, half, 7, 2.6, who), meet = tall - 42, back = (line.long - span) / 2;
    for (const s of [2, line.long - 2, back * 0.45, line.long - back * 0.45]) for (const t of [-8, 8]) block(line, s, 1.8, t - 2, t + 2, 0, height(s) - 2.4, CONCRETE, who);
    for (const way of [-1, 1]) {
      const s = line.long / 2 + (way * span) / 2;
      for (const w of [-1, 1]) {
        const at = (t, u, a, b) => outline(line, s, w * t, u, a, b);
        solid(at(9, 0, 3.6, 2.6), at(21, top - 5, 3.2, 2.2), 0, LIT, who);
        solid(at(21, top - 5, 3.2, 2.2), at(2, meet, 2.6, 1.9), 0, LIT, who);
      }
      solid(outline(line, s, 0, top - 8, 2.2, 21), outline(line, s, 0, top - 4, 2.2, 21), 0, LIT, who);
      solid(outline(line, s, 0, meet - 3, 2.7, 3.9), outline(line, s, 0, tall - 16, 2.1, 2.1), 0, LIT, who);
      turned(line, s, 0, [[2.1, tall - 17], [2.6, tall - 15], [2.1, tall - 12], [1.4, tall - 8], [0.7, tall - 4], [0, tall]], 10, GOLD, who);
      block(line, s, 9, -14, 14, 0, 3, CONCRETE, who);
      for (const w of [-1, 1]) for (const [side, reach] of [[-way, span / 2 - 5], [way, back - 6]]) fan(line, s, side, cables, [w * (half - 0.6), 16, reach], [w * 1.2, meet + 2, tall - 19], height);
    }
  }
  bhumibol(main.bhumibol1, 326, 164, 13, BHUMIBOL1);
  bhumibol(main.bhumibol2, 398, 173, 16, BHUMIBOL2);

  // Rama IX: one row of cables down the middle, four fans of 17, from two single pylons.
  {
    const line = path(main.rama9), who = RAMA9, top = 45.15, height = hung(line, top, 16.5, 6, 4, who);
    for (const way of [-1, 1]) {
      const s = line.long / 2 + way * 225;
      block(line, s, 4, -8, 8, 0, top - 3.4, CONCRETE, who); block(line, s, 9, -14, 14, 0, 3, CONCRETE, who);
      solid(outline(line, s, 0, top - 1, 2.25, 1.5), outline(line, s, 0, top + 87, 1.5, 1.25), 0, YELLOW, who);
      fan(line, s, -way, 17, [0, 25, 218], [0, top + 40, top + 83], height); fan(line, s, way, 17, [0, 25, 160], [0, top + 40, top + 83], height);
      for (const d of [60, 112, 163]) for (const t of [-6, 6]) block(line, s + way * d, 1.4, t - 1.8, t + 1.8, 0, height(s + way * d) - 3.8, CONCRETE, who);
    }
  }
  // Thotsamarachan: as long and as high, wider, with a pair of pylons at each end of the span.
  {
    const line = path(main.rama10), who = RAMA10, top = 45.15, height = hung(line, top, 21, 8, 4, who);
    for (const way of [-1, 1]) {
      const s = line.long / 2 + way * 225;
      block(line, s, 9, -24, 24, 0, 3, CONCRETE, who);
      for (const w of [-1, 1]) {
        solid(outline(line, s, w * 23, 0, 3, 2), outline(line, s, w * 23, top + 82, 1.7, 1.4), 0, LIT, who);
        turned(line, s, w * 23, [[1.6, top + 81], [2.2, top + 82.5], [1.5, top + 84.5], [0, top + 87]], 8, GOLD, who);
        fan(line, s, -way, 17, [w * 20, 25, 218], [w * 22, top + 38, top + 79], height); fan(line, s, way, 17, [w * 20, 25, 160], [w * 22, top + 38, top + 79], height);
      }
      solid(outline(line, s, 0, top - 7, 2, 22), outline(line, s, 0, top - 3.8, 2, 22), 0, CONCRETE, who);
      for (const d of [60, 112, 163]) for (const t of [-9, 9]) block(line, s + way * d, 1.4, t - 2, t + 2, 0, height(s + way * d) - 3.8, CONCRETE, who);
    }
  }
  return kit.done([
    [BHUMIBOL1, "สะพานภูมิพล 1", "ช่วงข้ามแม่น้ำ 326 ม. เสาสูงราว 164 ม.", "ใต้สะพานสูงพ้นน้ำราว 50 ม."],
    [BHUMIBOL2, "สะพานภูมิพล 2", "ช่วงข้ามแม่น้ำ 398 ม. เสาสูงราว 173 ม.", "ใต้สะพานสูงพ้นน้ำราว 50 ม."],
    [RAMA9, "สะพานพระราม 9", "ช่วงข้ามแม่น้ำ 450 ม. สายเคเบิล 68 เส้น", "ใต้สะพานสูงพ้นน้ำ 41 ม."],
    [RAMA10, "สะพานทศมราชัน", "ช่วงข้ามแม่น้ำ 450 ม. กว้าง 42 ม.", "ใต้สะพานสูงพ้นน้ำ 41 ม."],
  ]);
}
