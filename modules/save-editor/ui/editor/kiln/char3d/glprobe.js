// SPDX-License-Identifier: MIT
// Is the WebGL here drawn by the CPU? WebKitGTK (the Linux launcher) hides the GPU's name ("Apple GPU" whatever the
// card), so a software GL (Mesa's llvmpipe: no GPU driver, a VM, a container) can't be told by name. There the BC
// textures cost the most: llvmpipe decodes every BC texel it samples, so the first frame took ~3 s with the KTX2 art and
// ~0.4 s with the 8-bit pictures (char3d-renderer REVIEW, WebKitGTK xvfb-soft). This probe times sampling a small BC7
// texture against the same picture in RGBA8, after a first untimed draw of each (shader compile and upload out of the
// count): on a GPU both take well under a millisecond; on llvmpipe the BC draw is many times slower.
//
// A slow first reading is read again (up to 3 in all, the fastest of each kind kept): a hitch (a busy CPU, a GC pause,
// the GPU waking up) slows one reading, llvmpipe slows every one, so a real GPU is never taken for software by one
// hitch. On a GPU the first reading is quick and the only one (~1 ms in all).
//
// softwareGl(gl, probed) -> {software: boolean, why: 'name' | 'timing' | null, bcMs, rgbaMs}
// Known by name (probeGpu: SwiftShader, llvmpipe ...) needs no timing. A GPU without BPTC takes the pictures anyway, so
// the probe only runs where it can matter. The answer is kept for the page's life (one probe per launcher start).

let kept = null;

/** The rule, apart from the timing (unit-tested): slow BC sampling, well above the RGBA8 draw. */
export function slowBc(bcMs, rgbaMs) {
  if (!Number.isFinite(bcMs) || !Number.isFinite(rgbaMs)) return false;
  return bcMs > 12 && bcMs > 3 * Math.max(rgbaMs, 0.5);
}

const VS = '#version 300 es\nin vec2 p; out vec2 uv; void main() { uv = p * 0.5 + 0.5; gl_Position = vec4(p, 0.0, 1.0); }';
// many taps per pixel, spread over the texture, so the sampling cost (not the fill) is what is timed
const FS = '#version 300 es\nprecision highp float; uniform sampler2D t; in vec2 uv; out vec4 o; void main() {'
  + ' vec4 s = vec4(0.0); for (int i = 0; i < 16; i++) { float f = float(i) / 16.0; s += texture(t, fract(uv * 3.0 + vec2(f, f * 0.7))); }'
  + ' o = s / 16.0; }';

/** The timing the rule reads: `sample()` -> {bcMs, rgbaMs} | null, taken again while it reads as slow BC (at most
 *  `tries` in all); the fastest BC and RGBA8 times kept. Null when the first sample fails. */
export function settleTiming(sample, tries = 3) {
  let best = sample();
  for (let i = 1; best && i < tries && slowBc(best.bcMs, best.rgbaMs); i++) {
    const t = sample();
    if (!t) break;
    best = { bcMs: Math.min(best.bcMs, t.bcMs), rgbaMs: Math.min(best.rgbaMs, t.rgbaMs) };
  }
  return best;
}

function timeDraw(gl, draw) {
  const px = new Uint8Array(4);
  draw();
  gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);  // the first draw: compile and upload, not counted
  const t0 = performance.now();
  draw(); draw();
  gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px);  // waits for the GPU (or the CPU) to finish
  return (performance.now() - t0) / 2;
}

/** Times BC7 against RGBA8 sampling on `gl` (a WebGL2 context the view owns; its state is put back as three expects:
 *  the probe uses its own program, buffer, textures and framebuffer and deletes them). */
export function timeBc(gl) {
  const ext = gl.getExtension('EXT_texture_compression_bptc');
  if (!ext) return null;
  const N = 256, S = 192;
  const made = [];
  const keep = { fb: gl.getParameter(gl.FRAMEBUFFER_BINDING), prog: gl.getParameter(gl.CURRENT_PROGRAM), vao: gl.getParameter(gl.VERTEX_ARRAY_BINDING),
    buf: gl.getParameter(gl.ARRAY_BUFFER_BINDING), tex: gl.getParameter(gl.TEXTURE_BINDING_2D), unit: gl.getParameter(gl.ACTIVE_TEXTURE),
    vp: gl.getParameter(gl.VIEWPORT) };
  try {
    for (let i = 0; i < 8 && gl.getError() !== gl.NO_ERROR; i++) { /* errors from before the probe */ }
    const sh = (type, src) => { const s = gl.createShader(type); made.push(['Shader', s]); gl.shaderSource(s, src); gl.compileShader(s); return s; };
    const prog = gl.createProgram(); made.push(['Program', prog]);
    gl.attachShader(prog, sh(gl.VERTEX_SHADER, VS)); gl.attachShader(prog, sh(gl.FRAGMENT_SHADER, FS));
    gl.bindAttribLocation(prog, 0, 'p');
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return null;
    const vao = gl.createVertexArray(); made.push(['VertexArray', vao]);
    gl.bindVertexArray(vao);
    const buf = gl.createBuffer(); made.push(['Buffer', buf]);
    gl.bindBuffer(gl.ARRAY_BUFFER, buf);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    // the target: an RGBA8 framebuffer of its own
    const target = gl.createTexture(); made.push(['Texture', target]);
    gl.bindTexture(gl.TEXTURE_2D, target);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA8, S, S);
    const fb = gl.createFramebuffer(); made.push(['Framebuffer', fb]);
    gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, target, 0);
    gl.viewport(0, 0, S, S);
    gl.useProgram(prog);
    gl.activeTexture(gl.TEXTURE0);
    gl.uniform1i(gl.getUniformLocation(prog, 't'), 0);
    // BC7 blocks with varied bits (mode 6 headers), and an RGBA8 picture of the same size
    const blocks = new Uint8Array((N / 4) * (N / 4) * 16);
    for (let i = 0; i < blocks.length; i++) blocks[i] = (i * 2654435761) >>> 24;
    for (let b = 0; b < blocks.length; b += 16) blocks[b] = 0x40;
    const bc = gl.createTexture(); made.push(['Texture', bc]);
    gl.bindTexture(gl.TEXTURE_2D, bc);
    gl.compressedTexImage2D(gl.TEXTURE_2D, 0, ext.COMPRESSED_RGBA_BPTC_UNORM_EXT, N, N, 0, blocks);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    const rgbaTex = gl.createTexture(); made.push(['Texture', rgbaTex]);
    gl.bindTexture(gl.TEXTURE_2D, rgbaTex);
    const rgba = new Uint8Array(N * N * 4);
    for (let i = 0; i < rgba.length; i++) rgba[i] = (i * 2654435761) >>> 24;
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, N, N, 0, gl.RGBA, gl.UNSIGNED_BYTE, rgba);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    const draw = (tex) => () => { gl.bindTexture(gl.TEXTURE_2D, tex); gl.drawArrays(gl.TRIANGLES, 0, 3); };
    const t = settleTiming(() => ({ rgbaMs: timeDraw(gl, draw(rgbaTex)), bcMs: timeDraw(gl, draw(bc)) }));
    // a GL error (the BC upload refused, a lost context) leaves the timings meaningless
    return gl.getError() === gl.NO_ERROR ? t : null;
  } catch {
    return null;
  } finally {
    for (const [kind, o] of made.reverse()) { try { gl[`delete${kind}`](o); } catch { /* freeing what we made */ } }
    gl.bindFramebuffer(gl.FRAMEBUFFER, keep.fb);
    gl.useProgram(keep.prog);
    gl.bindVertexArray(keep.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, keep.buf);
    gl.activeTexture(keep.unit);
    gl.bindTexture(gl.TEXTURE_2D, keep.tex);
    if (keep.vp) gl.viewport(keep.vp[0], keep.vp[1], keep.vp[2], keep.vp[3]);
  }
}

/** Whether `gl` is a software GL: by its name when it shows one, else by timing (once per page). */
export function softwareGl(gl, probed) {
  if (probed?.software) return { software: true, why: 'name', bcMs: null, rgbaMs: null };
  if (kept) return kept;
  const t = timeBc(gl);
  kept = t ? { software: slowBc(t.bcMs, t.rgbaMs), why: slowBc(t.bcMs, t.rgbaMs) ? 'timing' : null, ...t }
    : { software: false, why: null, bcMs: null, rgbaMs: null };
  return kept;
}

/** Tests: forget the kept answer. */
export function resetSoftwareGl() { kept = null; }
