// Small WebGL 2 helpers shared by the globe and the 3D terrain. No library: the page stays light.

export function context(canvas, options) {
  try { return canvas.getContext("webgl2", options); } catch (e) { return null; }
}

export function program(gl, vertex, fragment) {
  const p = gl.createProgram();
  for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
    const s = gl.createShader(type);
    gl.shaderSource(s, "#version 300 es\nprecision highp float;\n" + source);
    gl.compileShader(s);
    gl.attachShader(p, s);
  }
  gl.linkProgram(p);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) {
    const log = [gl.getProgramInfoLog(p)].concat((gl.getAttachedShaders(p) || []).map((s) => gl.getShaderInfoLog(s)));
    throw new Error(log.join("\n"));
  }
  const u = {};
  const n = gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS);
  for (let i = 0; i < n; i++) {
    const name = gl.getActiveUniform(p, i).name;
    u[name] = gl.getUniformLocation(p, name);
  }
  return { p, u };
}

export function image(url) {
  return new Promise((ok, fail) => {
    const im = new Image();
    im.decoding = "async";
    im.onload = () => (im.decode ? im.decode().then(() => ok(im), () => ok(im)) : ok(im));
    im.onerror = () => fail(new Error("can't load " + url));
    im.src = url;
  });
}

export function texture(gl, im, repeat) {
  const t = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, t);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, im);
  gl.generateMipmap(gl.TEXTURE_2D);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, repeat ? gl.REPEAT : gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  const a = gl.getExtension("EXT_texture_filter_anisotropic");
  if (a) gl.texParameterf(gl.TEXTURE_2D, a.TEXTURE_MAX_ANISOTROPY_EXT, Math.min(8, gl.getParameter(a.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));
  return t;
}

/** Phones and data savers get the half-size pictures. */
export const small = Math.min(screen.width, screen.height) < 700 || !!(navigator.connection && navigator.connection.saveData);

export const calm = matchMedia("(prefers-reduced-motion: reduce)");

/**
 * A grid of whole numbers: zlib-packed, low bytes then high bytes of 16-bit changes from the
 * planar guess (west + north - northwest). A picture would do, but some private browsing modes
 * add noise to pixels read back from a canvas.
 */
export async function grid(url, cols, rows) {
  const r = await fetch(url);
  if (!r.ok) throw new Error("can't load " + url);
  const b = new Uint8Array(await new Response(r.body.pipeThrough(new DecompressionStream("deflate"))).arrayBuffer());
  const n = cols * rows, v = new Float32Array(n);
  if (b.length !== n * 2) throw new Error(url + " has the wrong size");
  for (let i = 0; i < n; i++) {
    const west = i % cols ? v[i - 1] : 0, north = i >= cols ? v[i - cols] : 0;
    const both = i % cols && i >= cols ? v[i - cols - 1] : 0;
    v[i] = west + north - both + (((b[i] | (b[n + i] << 8)) << 16) >> 16);
  }
  return v;
}
