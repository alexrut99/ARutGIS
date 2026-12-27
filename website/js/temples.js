// Temples and palaces of old Bangkok for the 3D city: Wat Arun, Wat Phra Kaew and the Grand Palace,
// Wat Pho, the Golden Mount, Loha Prasat, Wat Suthat and the Giant Swing. Where they stand and how
// wide they are is from the map data; which heights are published: ../img/3d/README.md.
import { path, paint, GOLD, GREEN } from "./spans.js";

const FIRST = 65100; // number of the first temple when tapped
const WHITE = paint(28, 28, 26, false), STONE = paint(24, 23, 21, false), DARK = paint(7, 6, 6, false), RED = paint(22, 5, 4, false), RUST = paint(23, 9, 4);
const ORANGE = paint(20, 11, 6), LEAF = paint(7, 13, 8), BLUE = paint(8, 11, 17), CREAM = paint(27, 26, 22), SHELL = paint(22, 23, 20), CLAY = paint(21, 15, 11), SAND = paint(24, 20, 13), SUN = paint(29, 23, 6);

const round = (n) => Array.from({ length: n }, (_, i) => [Math.cos((2 * Math.PI * i) / n), Math.sin((2 * Math.PI * i) / n)]);
const SQUARE = [[1, -1], [1, 1], [-1, 1], [-1, -1]];
/** A square whose corners are stepped in, as Thai towers have them. */
const stepped = (...steps) => {
  const c = steps.flatMap((v, i) => { const next = steps[steps.length - 1 - i]; return [[next, v], [steps[steps.length - 2 - i] ?? v, v]]; });
  return [0, 1, 2, 3].flatMap((q) => c.map(([a, b]) => [[a, b], [-b, a], [-a, -b], [b, -a]][q]));
};
const CORNERS = stepped(0.58, 0.74, 0.87, 1), FEW = stepped(0.62, 0.82, 1);

export async function temples(kit) {
  const r = await fetch("img/3d/phut-temples.json"); if (!r.ok) throw new Error("can't load the temples");
  const at = await r.json(), { sweep, block, solid, outline, bar, loft, gable } = kit, about = [];
  let who = FIRST - 1;
  const name = (...text) => { about.push([++who, ...text]); };
  const place = (k) => at[k].slice(0, 2), turned = (k) => (at[k][4] * Math.PI) / 180;
  /** The line down the middle of a building, longer than it by 20 m at each end; `cross` for the line across it. */
  function axis([x, y, long, wide, angle], cross) {
    const w = ((angle + (cross ? 90 : 0)) * Math.PI) / 180, l = (cross ? wide : long) / 2 + 20, a = Math.cos(w) * l, b = Math.sin(w) * l;
    return path([x - a, y - b, x + a, y + b], [x, y]);
  }

  /**
   * A roof from `-half` to `half` along a line, `w` wide to each side, with its eaves at `low` and
   * its ridge `high` above: three slopes, each steeper than the one below, edged in a second colour.
   */
  function roof(line, half, w, low, high, main, edge, front) {
    const m = line.mid, skirts = [[w, low, w * 0.68, low + high * 0.2], [w * 0.66, low + high * 0.24, w * 0.35, low + high * 0.54], [w * 0.33, low + high * 0.58, 0, low + high]];
    const e = Math.min(1, half * 0.12), faces = (a, b, kind) => skirts.flatMap(([t0, u0, t1, u1]) => {
      const f = (v) => [t0 + (t1 - t0) * v, u0 + (u1 - u0) * v], [p, q] = [f(a), f(b)];
      return [[q[0], q[1], p[0], p[1], kind], [-p[0], p[1], -q[0], q[1], kind]];
    });
    for (const [a, b] of [[-half, -half + e], [half - e, half]]) sweep(line, [m + a, m + b], () => faces(0, 1, edge), who);
    sweep(line, [m - half + e, m + half - e], () => [...faces(0, 0.16, edge), ...faces(0.16, 1, main)], who);
    for (const way of [-1, 1]) {
      const s = m + way * (half - 0.35);
      gable(line, s, way, [[0, low], [w, low], [w * 0.67, low + high * 0.22], [w * 0.34, low + high * 0.56], [0, low + high], [-w * 0.34, low + high * 0.56], [-w * 0.67, low + high * 0.22], [-w, low]], front, who);
      // The horns at the ridge and the eaves.
      bar(line, [m + way * (half - 0.3), 0, low + high - 0.2], [m + way * (half + 0.7), 0, low + high + Math.min(2.4, high * 0.22)], 0.13, GOLD, who);
      for (const t of [-1, 1]) for (const [t0, u0] of skirts) bar(line, [m + way * (half - 0.2), t * t0, u0], [m + way * (half + 0.15), t * (t0 + 0.5), u0 + 0.8], 0.1, GOLD, who);
    }
  }
  /** A hall with a tiered roof: `tiers` roofs, each shorter and higher than the one before. */
  function hall(rect, { base = 1.2, wall = 7, high = rect[3] * 0.62, tiers = 3, main = ORANGE, edge = LEAF, front = GOLD, walls = WHITE, posts = 2, cross } = {}) {
    const line = axis(rect, cross), l = (cross ? rect[3] : rect[2]) / 2, w = (cross ? rect[2] : rect[3]) / 2, m = line.mid;
    if (base) block(line, m, l, -w, w, 0, base, STONE, who);
    const s = posts && w > 5 ? posts : 0.5, top = base + wall;
    block(line, m, l - s - 0.6, -w + s, w - s, base, top, walls, who);
    // Doors and windows along the walls, columns outside them.
    const n = Math.max(2, Math.round((l * 2) / 4.2));
    for (let i = 0; i <= n; i++) {
      const d = -l + 0.7 + ((2 * l - 1.4) * i) / n;
      for (const t of [-1, 1]) {
        if (s > 1) block(line, m + d, 0.36, t * (w - 0.7) - 0.36, t * (w - 0.7) + 0.36, base, top, walls, who);
        const g = d + (l - 0.7) / n; if (i < n && Math.abs(g) < l - s - 1.6) block(line, m + g, 0.6, t * (w - s) - 0.08, t * (w - s) + 0.08, base + wall * 0.18, base + wall * 0.68, GOLD, who);
      }
    }
    if (s > 1) for (const way of [-1, 1]) for (let t = -w + 0.7; t <= w; t += (2 * w - 1.4) / 4) block(line, m + way * (l - 0.7), 0.36, t - 0.36, t + 0.36, base, top, walls, who);
    for (let k = 0; k < tiers; k++) roof(line, l * (1 - k * 0.15) + 0.5, w + 0.5 - k * 0.25, top - 0.3 + k * high * 0.09, high, main, edge, front);
    return top - 0.3 + (tiers - 1) * high * 0.09 + high;
  }
  /** A pointed roof of many small storeys and a needle on top. */
  function crown(xy, turn, from, wide, storeys, to, colours) {
    const rings = [[wide, from]], body = (to - from) * 0.5;
    for (let i = 0; i < storeys; i++) {
      const f = i / storeys, g = (i + 1) / storeys, r = wide * (1 - f) ** 1.25 + 0.35, u = from + body * f, h = body * (g - f), c = colours[i % colours.length];
      rings.push([r, u + h * 0.12, GOLD], [r * 0.8, u + h * 0.7, c], [r * 0.74, u + h, c]);
    }
    rings.push([0.55, from + body * 1.04, GOLD], [0.6, from + body * 1.14, GOLD], [0.3, from + body * 1.4, GOLD], [0, to, GOLD]); loft(xy, turn, FEW, rings, who);
  }
  /** A Thai prang: a stepped foot, a niche storey and a ribbed cob that closes at the top. */
  function prang(xy, turn, wide, low, high, colours, plan = CORNERS, needle = 0.07) {
    const h = high - low, rings = [[wide, low]], top = 1 - needle, c = (i) => colours[i % colours.length];
    let i = 0; const go = (r, u) => rings.push([wide * r, low + h * u, c(i++)]);
    for (let k = 0; k < 5; k++) { const r = 1 - k * 0.1; go(r, 0.02 + k * 0.05); go(r - 0.03, 0.045 + k * 0.05); go(r - 0.09, 0.052 + k * 0.05); }
    go(0.47, 0.27); go(0.46, 0.4); go(0.54, 0.41); go(0.54, 0.425);
    for (let k = 0; k < 9; k++) { const f = k / 9, r = 0.5 * Math.sqrt(1 - f ** 2.3) + 0.02; go(r, 0.43 + (top - 0.43) * f); go(r * 0.95, 0.43 + (top - 0.43) * (f + 0.085)); go(r * 0.88, 0.43 + (top - 0.43) * (f + 0.09)); }
    go(0.06, top); rings.push([wide * 0.03, high - h * needle * 0.4, GOLD], [wide * 0.05, high - h * needle * 0.35, GOLD], [0, high, GOLD]);
    loft(xy, turn, plan, rings, who);
  }
  /** A bell-shaped chedi. */
  function bell(xy, wide, low, high, kind) {
    const h = high - low, sides = round(20), rings = [[wide, low]], go = (r, u) => rings.push([wide * r, low + h * u, kind]);
    for (const [r, u] of [[1, 0.05], [0.94, 0.055], [0.94, 0.1], [0.86, 0.105], [0.86, 0.15], [0.8, 0.16], [0.82, 0.19], [0.74, 0.2], [0.76, 0.225], [0.68, 0.235], [0.64, 0.3], [0.57, 0.38], [0.5, 0.43], [0.36, 0.465], [0.26, 0.475], [0.26, 0.52], [0.18, 0.525], [0.16, 0.56]]) go(r, u);
    for (let k = 0; k < 10; k++) { const r = 0.2 * (1 - k / 11); go(r, 0.565 + k * 0.027); go(r * 0.8, 0.58 + k * 0.027); }
    go(0.035, 0.86); go(0.02, 0.96); go(0, 1); loft(xy, 0, sides, rings, who);
  }

  // ---- Wat Arun
  {
    const c = place("prang"), a = turned("prang"), off = (x, y) => [c[0] + x * Math.cos(a) - y * Math.sin(a), c[1] + x * Math.sin(a) + y * Math.cos(a)];
    const line = path([...off(-50, 0), ...off(50, 0)], c), other = path([...off(0, -50), ...off(0, 50)], c), shades = [CREAM, SHELL, CREAM, CLAY, SHELL];
    name("พระปรางค์วัดอรุณ", "สูง 81.85 ม. จากฐานถึงยอด", "รูปทรงแต่ละชั้นเป็นค่าประมาณ");
    loft(c, a, SQUARE, [[27, 0], [27, 1.6, WHITE], [25.5, 1.6, STONE], [0, 1.6, STONE]], who);
    // Four terraces with railings, the figures that hold them up between.
    const rings = [[17, 1.6]], add = (r, u, k) => rings.push([r, u, k]);
    for (const [r, u, h] of [[17, 1.6, 7], [14.4, 8.6, 9], [11.9, 17.6, 9], [9.6, 26.6, 8.4]]) {
      for (let k = 0; k < 6; k++) { const v = u + (h * k) / 6, w = r - k * 0.24; add(w, v + 0.15, shades[k % 5]); add(w - 0.1, v + h / 9, shades[(k + 2) % 5]); add(w - 0.42, v + h / 6 - 0.1, shades[(k + 1) % 5]); }
      add(r - 1.1, u + h, CREAM); add(r - 1.1, u + h + 0.9, CREAM); add(r - 1.5, u + h + 0.9, CREAM); add(r - 1.5, u + h, CREAM);
    }
    loft(c, a, CORNERS, rings, who);
    prang(c, a, 8, 35, 81.85, shades, CORNERS, 0.1);
    // A small tower over the niche on each side, and stairs as steep as they are.
    for (const [x, y] of [[1, 0], [0, 1], [-1, 0], [0, -1]]) {
      prang(off(x * 4.9, y * 4.9), a, 1.9, 47, 62, shades, FEW);
      const l = x ? line : other, way = x || y;
      for (const [d0, u0, d1, u1] of [[20.5, 1.6, 15.7, 9.2], [17, 8.6, 13, 18.2], [14, 17.6, 10.6, 27.2], [11.6, 26.6, 8.4, 35]]) for (const t of [-1.5, 1.5]) bar(l, [l.mid + way * d0, t, u0], [l.mid + way * d1, t, u1], 0.35, WHITE, who);
      for (const [d0, u0, d1, u1] of [[20.5, 1.6, 15.7, 9.2], [17, 8.6, 13, 18.2], [14, 17.6, 10.6, 27.2], [11.6, 26.6, 8.4, 35]]) for (let t = -1; t <= 1; t += 0.5) bar(l, [l.mid + way * d0, t, u0 - 0.2], [l.mid + way * d1, t, u1 - 0.2], 0.27, SHELL, who);
    }
    for (const [x, y] of [[1, 1], [-1, 1], [-1, -1], [1, -1]]) prang(off(x * 20.4, y * 20.4), a, 5, 1.6, 31, shades);
    for (const [x, y] of [[1, 0], [0, 1], [-1, 0], [0, -1]]) { const p = off(x * 23, y * 23); loft(p, a, FEW, [[3.6, 1.6], [3.6, 4, CREAM], [3, 4, SHELL], [2.9, 9.5, CREAM], [3.4, 9.6, CLAY]], who); crown(p, a, 9.6, 3.4, 5, 20, [SHELL, CREAM]); }
    name("พระอุโบสถ วัดอรุณ", "ผังจากข้อมูลจริง ความสูงเป็นค่าประมาณ"); hall(at.arunUbosot, { wall: 8 });
    name("พระวิหาร วัดอรุณ", "ผังจากข้อมูลจริง ความสูงเป็นค่าประมาณ"); hall(at.arunWihan, { wall: 7 }); hall(at.arunBot, { wall: 5, tiers: 2 }); hall(at.arunNoi, { wall: 5, tiers: 2 });
    { const [x, y] = place("arunMondop"), t = turned("arunMondop"); loft([x, y], t, SQUARE, [[5, 0], [5, 2, STONE], [4, 2, STONE], [4, 8, WHITE]], who); crown([x, y], t, 8, 4.6, 5, 18, [CLAY, LEAF]); }
  }

  // ---- Wat Phra Kaew
  const guess = "ผังจากข้อมูลจริง ความสูงและลวดลายเป็นค่าประมาณ";
  name("พระอุโบสถ วัดพระแก้ว", "ประดิษฐานพระแก้วมรกต", guess); hall(at.ubosot, { base: 2.4, wall: 11, high: 17, tiers: 4, main: BLUE, edge: ORANGE, walls: SAND, posts: 3.4 });
  name("พระศรีรัตนเจดีย์", "เจดีย์ทรงระฆังสีทอง", guess); bell(place("chedi"), 8.2, 1.2, 40, GOLD);
  name("พระมณฑป", guess);
  { const c = place("mondop"), a = turned("mondop"); loft(c, a, SQUARE, [[9.5, 0], [9.5, 2.6, STONE], [0, 2.6, STONE]], who); loft(c, a, FEW, [[5, 2.6], [5, 12, LEAF], [7.2, 12, GOLD]], who); columns(c, a, 6.5, 2.6, 12, 5); crown(c, a, 12, 7.2, 7, 37, [LEAF, GOLD]); }
  name("ปราสาทพระเทพบิดร", "อาคารจตุรมุข ยอดทรงปรางค์", guess); { const top = cross(at.bidon, 13, { base: 2.6, wall: 9.5, high: 10.5, main: LEAF, edge: ORANGE, walls: BLUE, posts: 1.6 }); prang(place("bidon"), turned("bidon"), 4.4, top - 3.5, 41, [LEAF, SUN, LEAF], FEW); }
  name("พระวิหารยอด", guess); { const top = cross(at.yot, 8, { base: 1.8, wall: 6.5, high: 6, main: SHELL, edge: BLUE, walls: CREAM, posts: 0 }); crown(place("yot"), turned("yot"), top - 2, 2.6, 6, 28, [CREAM, SHELL]); }
  name("หอพระมณเฑียรธรรม", guess); hall(at.montien, { main: ORANGE, edge: LEAF, walls: WHITE });
  name("หอพระนาก", guess); hall(at.nak, { main: ORANGE, edge: LEAF });
  const row = [["พระสัมมาสัมพุทธมหาเจดีย์", 29, 29, 27], ["พระสัทธรรมปริยัติวรมหาเจดีย์", 8, 14, 24], ["พระอริยสงฆ์สาวกมหาเจดีย์", 27, 17, 18], ["พระอริยสาวิกาภิกษุสังฆมหาเจดีย์", 8, 19, 10], ["พระปัจเจกโพธิสัมพุทธมหาเจดีย์", 16, 10, 20], ["พระบรมจักรวรรดิราชามหาเจดีย์", 17, 23, 28], ["พระโพธิสัตว์กฤษฎามหาเจดีย์", 24, 8, 6], ["พระศรีอริยเมตตะมหาเจดีย์", 28, 23, 8]];
  row.forEach(([text, red, green, blue], i) => { name(text, "หนึ่งในพระปรางค์แปดองค์ แต่ละองค์สีต่างกัน", guess); prang(place(`p${i + 1}`), turned(`p${i + 1}`), 4.5, 0, 24, [paint(red, green, blue), paint(red, green, blue), paint(Math.min(31, red + 4), Math.min(31, green + 4), Math.min(31, blue + 4))], FEW); });
  name("พระสุวรรณเจดีย์", "ฐานกว้าง 8.5 ม. สูง 16 ม."); for (const k of ["suwan1", "suwan2"]) loft(place(k), turned(k), CORNERS, spire(4.25, 16, [GOLD]), who);
  name("พระระเบียงวัดพระแก้ว", "ผนังด้านในมีจิตรกรรมเรื่องรามเกียรติ์", guess); gallery(at.cloister);

  // ---- The Grand Palace
  name("พระที่นั่งจักรีมหาปราสาท", "อาคารแบบตะวันตก หลังคาทรงปราสาทสามยอด", guess);
  {
    const a = at.chakri[4], line = axis(at.chakri), m = line.mid;
    block(line, m, 41, -6, 6, 0, 14, CREAM, who);
    for (const d of [-37, 0, 37]) {
      block(line, m + d, 7, -9, 9, 0, 15.5, CREAM, who); const p = line.point(m + d), top = cross([p.x, p.y, 18, 18, a], 11, { base: 15.5, wall: 1.5, high: 7.5, main: LEAF, edge: ORANGE, posts: 0 });
      crown([p.x, p.y], (a * Math.PI) / 180, top - 2.5, 3.4, 7, d ? 40 : 46, [LEAF, GOLD]);
    }
    for (const w of [-19, 19]) roof(path([line.point(m + w - 40).x, line.point(m + w - 40).y, line.point(m + w + 40).x, line.point(m + w + 40).y], [line.point(m + w).x, line.point(m + w).y]), 12, 6.6, 14, 6.5, LEAF, ORANGE, GOLD);
    for (let d = -39; d <= 39; d += 3.25) for (const t of [-6, 6]) for (const u of [1.2, 5.6, 10]) block(line, m + d, 0.65, t - 0.08, t + 0.08, u, u + 2.8, DARK, who);
  }
  name("พระที่นั่งดุสิตมหาปราสาท", "ผังจตุรมุข ยอดทรงปราสาท", guess);
  { const box = [...at.dusit.slice(0, 4), at.chakri[4]], top = cross(box, 13, { base: 3, wall: 10, high: 10.5, main: LEAF, edge: ORANGE, posts: 0 }); crown(place("dusit"), (at.chakri[4] * Math.PI) / 180, top - 3, 4.4, 7, 47, [LEAF, GOLD]); }
  name("หมู่พระมหามณเฑียร", "พระที่นั่งอมรินทรวินิจฉัย ไพศาลทักษิณ และจักรพรรดิพิมาน", guess); for (const k of ["amarin", "paisan", "chakraphat"]) hall(at[k], { wall: 7, high: 10, main: ORANGE, edge: LEAF, posts: 0 });
  name("พระที่นั่งอื่นในพระบรมมหาราชวัง", guess); for (const k of ["siwalai", "sahathai", "rattana", "suthaisawan", "aphorn"]) hall(at[k], { wall: 6, high: at[k][3] * 0.5, tiers: 2, posts: 0 });
  name("กำแพงพระบรมมหาราชวัง", guess); fence(at.wall, 0.9, 4.6);
  name("ศาลหลักเมือง", guess); { const top = cross(at.lakmueang, 7.5, { base: 1, wall: 5.5, high: 5, main: CREAM, edge: SHELL, posts: 0 }); prang(place("lakmueang"), turned("lakmueang"), 2.4, top - 2, 20, [CREAM, SHELL], FEW); }

  // ---- Wat Pho
  name("พระอุโบสถ วัดโพธิ์", guess); hall(at.phoUbosot, { base: 2, wall: 10, high: 14, tiers: 3 });
  name("พระวิหารพระพุทธไสยาส", "ประดิษฐานพระนอน", guess); hall(at.phoReclining, { wall: 11, high: 14, tiers: 3 });
  name("พระวิหารทิศ วัดโพธิ์", guess); for (const k of ["phoSouth", "phoEast", "phoNorth", "phoWest"]) hall(at[k], { wall: 6 });
  for (const [k, reign, a, b] of [["rama1", "ศรีสรรเพชดาญาณ", LEAF, paint(12, 21, 12)], ["rama2", "ดิลกธรรมกรกนิทาน", CREAM, paint(29, 29, 28)], ["rama3", "มุนีบัตบริขาร", paint(26, 20, 6), SUN], ["rama4", "ทรงพระศรีสุริโยทัย", paint(5, 8, 17), paint(8, 13, 22)]]) {
    name(`พระมหาเจดีย์${reign}`, "สูง 42 ม. หนึ่งในพระมหาเจดีย์สี่รัชกาล"); loft(place(k), turned(k), CORNERS, spire(7.8, 42, [a, b, a, CREAM]), who);
  }
  name("พระมณฑป วัดโพธิ์", guess); { const c = place("phoMondop"), a = turned("phoMondop"), top = cross(at.phoMondop, 8, { base: 1.4, wall: 6, high: 5.5, posts: 0 }); crown(c, a, top - 2, 2.6, 5, 24, [LEAF, SUN]); }

  // ---- The Golden Mount
  name("ภูเขาทอง วัดสระเกศ", "สูง 76.5 ม. ถึงยอดเจดีย์ บันได 344 ขั้น", "รูปทรงเนินเป็นค่าประมาณ");
  {
    const c = place("mount"), a = turned("mount"), plan = []; for (let i = 0; i < at.hill.length; i += 2) plan.push([(at.hill[i] - c[0]) / 30, (at.hill[i + 1] - c[1]) / 30]);
    if (plan.reduce((t, p, i) => { const q = plan[(i + 1) % plan.length]; return t + p[0] * q[1] - p[1] * q[0]; }, 0) < 0) plan.reverse();
    const hill = [[30, 0], [29.4, 4, STONE], [28, 4.2, GREEN], [26.6, 11, STONE], [25, 13, GREEN], [23.6, 20, STONE], [21.8, 22, GREEN], [20.4, 29, STONE], [18.6, 31, GREEN], [17.4, 40, STONE], [0, 40, STONE]]; loft(c, 0, plan, hill, who);
    const wide = (u) => { let i = 1; while (i < hill.length - 2 && hill[i][1] < u) i++; const [p, q] = [hill[i - 1], hill[i]]; return p[0] + ((q[0] - p[0]) * (u - p[1])) / (q[1] - p[1]); };
    const edge = (w) => { let far = 0; plan.forEach((p, i) => { const q = plan[(i + 1) % plan.length], x = Math.cos(w), y = Math.sin(w), d = x * (q[1] - p[1]) - y * (q[0] - p[0]), t = (p[0] * (q[1] - p[1]) - p[1] * (q[0] - p[0])) / d, v = (p[0] * y - p[1] * x) / d; if (t > far && v >= 0 && v <= 1) far = t; }); return far; };
    // The stairs wind round the hill twice, behind a white parapet.
    const turn = []; for (let i = 0; i <= 120; i++) { const w = 1.2 + (i / 120) * 4 * Math.PI, u = (i / 120) * 40, d = wide(u) * edge(w) + 1; turn.push(c[0] + Math.cos(w) * d, c[1] + Math.sin(w) * d); }
    const way = path(turn), steps = Array.from({ length: 161 }, (_, i) => (way.long * i) / 160); sweep(way, steps, (s) => { const u = (s / way.long) * 40; return [[-1.3, u - 3, -1.3, u + 1, WHITE], [-1.3, u + 1, -0.9, u + 1, WHITE], [-0.9, u + 1, -0.9, u, WHITE], [-0.9, u, 1.2, u, STONE]]; }, who);
    for (let i = 0; i < 130; i++) { const w = i * 2.39996, f = (i * 0.7549) % 1, u = f * 36, d = wide(u) * edge(w) + (i % 3 ? 0.5 : 4 * (1 - f)), g = 1.1 + ((i * 7) % 5) * 0.32, x = [c[0] + Math.cos(w) * d, c[1] + Math.sin(w) * d], low = i % 3 ? u : 0; loft(x, w, round(6), [[g * 0.6, low], [g, low + g, GREEN], [g * 0.7, low + g * 1.9, GREEN], [0, low + g * 2.4, GREEN]], who); }
    loft(c, a, SQUARE, [[12, 40], [12, 48, WHITE], [12.6, 48, WHITE], [12.6, 49.2, WHITE], [0, 49.2, STONE]], who);
    const line = axis(at.mount), over = axis(at.mount, true); for (const l of [line, over]) for (const t of [-12, 12]) for (let d = -9; d <= 9; d += 4.5) block(l, l.mid + d, 1, t - 0.1, t + 0.1, 41.5, 46.5, DARK, who);
    bell(c, 6.2, 49.2, 76.5, GOLD); for (const [x, y] of [[1, 1], [1, -1], [-1, 1], [-1, -1]]) bell([c[0] + x * 9.6 * Math.cos(a) - y * 9.6 * Math.sin(a), c[1] + x * 9.6 * Math.sin(a) + y * 9.6 * Math.cos(a)], 1.5, 49.2, 56, GOLD);
  }

  // ---- Loha Prasat: 24, 12 and 1 spires on three storeys
  name("โลหะปราสาท วัดราชนัดดาราม", "สูง 36 ม. มียอด 37 ยอด", "รูปทรงแต่ละชั้นเป็นค่าประมาณ");
  {
    const c = place("loha"), a = turned("loha"), line = axis(at.loha), over = axis(at.loha, true), off = (x, y) => [c[0] + x * Math.cos(a) - y * Math.sin(a), c[1] + x * Math.sin(a) + y * Math.cos(a)];
    const tier = (half, from, to) => {
      loft(c, a, SQUARE, [[half, from], [half, to - 0.5, WHITE], [half + 0.5, to - 0.5, WHITE], [half + 0.5, to, WHITE], [0, to, STONE]], who);
      for (const l of [line, over]) for (const t of [-half, half]) for (let d = -half + 1.8; d < half - 1; d += 3) block(l, l.mid + d, 0.8, t - 0.08, t + 0.08, from + 1, to - 1.8, DARK, who);
    };
    const kiosk = (x, y, low, r, high) => { const p = off(x, y); loft(p, a, FEW, [[r, low], [r, low + r * 1.7, WHITE], [r * 1.25, low + r * 1.75, GOLD], [r * 1.05, low + r * 2.2, GOLD], [r * 0.95, low + r * 2.25, GOLD], [r * 0.7, low + r * 2.8, GOLD], [r * 0.6, low + r * 2.85, GOLD], [r * 0.35, low + r * 3.5, GOLD], [r * 0.12, low + r * 4.2, GOLD], [0, high, GOLD]], who); };
    const ring = (n, half, low, r, high) => { for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) if (!i || !j || i === n - 1 || j === n - 1) kiosk(-half + (2 * half * i) / (n - 1), -half + (2 * half * j) / (n - 1), low, r, high); };
    tier(19.2, 0, 9); ring(7, 17.4, 9, 1.5, 18); tier(12, 9, 16.5); ring(4, 10.2, 16.5, 1.5, 25.5); tier(6, 16.5, 23); kiosk(0, 0, 23, 2.6, 36);
  }

  // ---- Wat Suthat and the Giant Swing
  name("พระวิหารหลวง วัดสุทัศน์", guess); hall(at.suthat, { base: 2.6, wall: 12, high: 15, tiers: 3, posts: 3.4 });
  name("พระอุโบสถ วัดสุทัศน์", guess); hall(at.suthatUbosot, { base: 2, wall: 11, high: 13, tiers: 3 });
  name("เสาชิงช้า", "สูง 21.15 ม.");
  {
    const c = [2544.2, 1054.1], line = path([c[0] - 30, c[1] - 1.5, c[0] + 30, c[1] + 1.5], c), m = line.mid;
    loft(c, 0, round(16), [[7.5, 0], [7.5, 0.8, STONE], [6.5, 0.8, STONE], [6.5, 1.6, WHITE], [0, 1.6, STONE]], who);
    for (const w of [-1, 1]) { bar(line, [m + w * 3.4, 0, 1.6], [m + w * 2.6, 0, 18.6], 0.55, RED, who); for (const t of [-1, 1]) bar(line, [m + w * 3.6, t * 2.4, 1.6], [m + w * 3, 0, 11], 0.34, RED, who); }
    for (const [u, l] of [[17.2, 4], [18.6, 4.4]]) bar(line, [m - l, 0, u], [m + l, 0, u], 0.32, RED, who);
    const board = [[-4.2, 18.9], [4.2, 18.9], [3.4, 19.6], [1.6, 19.9], [0.5, 20.7], [0, 21.15], [-0.5, 20.7], [-1.6, 19.9], [-3.4, 19.6]], side = path([c[0] - 0.05 * 30, c[1] - 30, c[0] - 0.05 * -30, c[1] + 30], c);
    for (const way of [-1, 1]) gable(side, side.mid + way * 0.15, way, [[0, 18.9], ...board.map(([t, u]) => [-t, u])], RUST, who);
  }
  return about;

  /** Columns round a square room, `n` to a side. */
  function columns([x, y], a, half, low, high, n) {
    const l = path([x - 40 * Math.cos(a), y - 40 * Math.sin(a), x + 40 * Math.cos(a), y + 40 * Math.sin(a)], [x, y]);
    for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) if (!i || !j || i === n - 1 || j === n - 1) { const d = -half + (2 * half * i) / (n - 1), t = -half + (2 * half * j) / (n - 1); block(l, l.mid + d, 0.4, t - 0.4, t + 0.4, low, high, GOLD, who); }
  }
  /** Two halls across each other, each arm `wide` across. Gives how high the ridge is. */
  function cross(rect, wide, opts) {
    const [x, y, long, broad, a] = rect;
    hall([x, y, long, wide, a], { tiers: 3, ...opts }); return hall([x, y, broad, wide, a + 90], { tiers: 3, ...opts });
  }
  /** A square chedi with stepped corners and a tall ringed spire. */
  function spire(wide, high, colours) {
    const rings = [[wide, 0]]; let i = 0; const go = (r, u) => rings.push([wide * r, high * u, colours[i++ % colours.length]]);
    for (let k = 0; k < 6; k++) { const r = 1 - k * 0.095; go(r, 0.01 + k * 0.05); go(r - 0.04, 0.035 + k * 0.05); go(r - 0.09, 0.045 + k * 0.05); }
    go(0.4, 0.33); go(0.33, 0.42); go(0.24, 0.47); go(0.27, 0.475); go(0.27, 0.5); go(0.18, 0.505);
    for (let k = 0; k < 11; k++) { const r = 0.19 * (1 - k / 12.5); go(r, 0.52 + k * 0.03); go(r * 0.75, 0.538 + k * 0.03); }
    go(0.03, 0.87); rings.push([wide * 0.02, high * 0.96, GOLD], [0, high, GOLD]); return rings;
  }
  /** A roofed gallery along a ring of corners. */
  function gallery(flat) {
    const n = flat.length / 2;
    for (let i = 0; i < n; i++) {
      const p = flat.slice(2 * i, 2 * i + 2), q = [flat[(2 * i + 2) % flat.length], flat[(2 * i + 3) % flat.length]], l = Math.hypot(q[0] - p[0], q[1] - p[1]); if (l < 2) continue;
      const line = path([...p, ...q]); block(line, l / 2, l / 2 + 3, -3, 3, 0, 5, WHITE, who); roof({ ...line, mid: l / 2 }, l / 2 + 3, 3.9, 4.8, 4, ORANGE, LEAF, GOLD);
    }
  }
  /** A white wall with a rim along a ring of corners. */
  function fence(flat, thick, high) {
    for (let i = 0; i < flat.length; i += 2) {
      const j = (i + 2) % flat.length, l = Math.hypot(flat[j] - flat[i], flat[j + 1] - flat[i + 1]); if (l < 0.5) continue;
      const line = path([flat[i], flat[i + 1], flat[j], flat[j + 1]]); block(line, l / 2, l / 2 + 0.3, -thick / 2, thick / 2, 0, high, WHITE, who); block(line, l / 2, l / 2 + 0.4, -thick, thick, high - 0.9, high - 0.5, WHITE, who);
    }
  }
}
