// The "advanced GIS" section: the before-and-after sliders, and the geoid map that gives its
// height wherever it is touched.
import { grid } from "./gl.js";

document.querySelectorAll(".cmp input").forEach((r) => {
  const set = () => r.parentElement.style.setProperty("--at", r.value + "%");
  r.addEventListener("input", set);
  set();
});

const map = document.querySelector("#geoid");
if (map) {
  // Every third point of the app's 1-minute grids: 5–21°N, 97–106°E, in millimetres,
  // N kept 30 m higher so that its first value fits in 16 bits.
  const COLS = 181, ROWS = 321, pic = map.querySelector("img"), pin = map.querySelector(".pin");
  const out = (id, v) => { document.getElementById(id).textContent = v; };
  const sign = (v, plus) => (v < 0 ? "−" : plus ? "+" : "") + Math.abs(v).toFixed(2) + " ม.";
  let grids = null;
  const load = () => (grids = grids || Promise.all(["geoid", "geoid-diff"].map((n) => grid(`img/3d/${n}.bin`, COLS, ROWS))).catch((e) => { grids = null; throw e; }));
  const at = (g, u, v) => {
    const x = u * (COLS - 1), y = v * (ROWS - 1), i = Math.min(COLS - 2, x | 0), j = Math.min(ROWS - 2, y | 0), f = x - i, h = y - j, a = j * COLS + i;
    return ((g[a] * (1 - f) + g[a + 1] * f) * (1 - h) + (g[a + COLS] * (1 - f) + g[a + COLS + 1] * f) * h) / 1000;
  };
  async function read(e) {
    const r = pic.getBoundingClientRect(), box = map.getBoundingClientRect();
    const u = Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)), v = Math.min(1, Math.max(0, (e.clientY - r.top) / r.height));
    let n, d;
    try { [n, d] = await load(); } catch (err) { return; }
    pin.style.setProperty("--x", u * 100 + "%");
    pin.style.setProperty("--y", ((v * r.height) / box.height) * 100 + "%");
    const N = at(n, u, v) - 30;
    out("g-at", `${(21 - 16 * v).toFixed(2)}°N ${(97 + 9 * u).toFixed(2)}°E`);
    out("g-n", sign(N)); out("g-d", sign(at(d, u, v), true)); out("g-h", sign(100 - N));
  }
  map.addEventListener("pointerdown", read);
  map.addEventListener("pointermove", (e) => { if (e.pointerType === "mouse" || e.buttons) read(e); });
  document.querySelectorAll("[data-geo]").forEach((b) => b.addEventListener("click", () => {
    document.querySelectorAll("[data-geo]").forEach((o) => o.setAttribute("aria-pressed", o === b));
    pic.src = `img/3d/geoid-${b.dataset.geo}.webp`;
  }));
  new IntersectionObserver((es, o) => { if (es.some((e) => e.isIntersecting)) { o.disconnect(); load().catch(() => {}); } }, { rootMargin: "300px" }).observe(map);
}
