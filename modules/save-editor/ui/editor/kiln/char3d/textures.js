// SPDX-License-Identifier: MIT
// Textures of the character art: the GPU probe (WebGL2 and the BC texture extensions), BCn files (KTX2, no
// supercompression) handed to the GPU as they are when it takes them, and the RGBA picture (WebP/PNG) otherwise.
import * as THREE from 'three';

/** The WebGL extensions behind each BC format. */
export const BC_EXTENSIONS = {
  s3tc: 'WEBGL_compressed_texture_s3tc',          // BC1
  s3tcSrgb: 'WEBGL_compressed_texture_s3tc_srgb', // BC1 sRGB
  rgtc: 'EXT_texture_compression_rgtc',           // BC4, BC5
  bptc: 'EXT_texture_compression_bptc',           // BC7 (and its sRGB form)
};

const SOFTWARE = /swiftshader|llvmpipe|softpipe|software|basic render driver|microsoft basic/i;

/** What the context can do: {webgl2, renderer, software, bc: {s3tc, s3tcSrgb, rgtc, bptc}, maxTexture}. Works on any
 *  object with getExtension/getParameter (the unit tests pass a fake). */
export function probeGpu(gl) {
  if (!gl) return { webgl2: false, renderer: '', software: false, bc: { s3tc: false, s3tcSrgb: false, rgtc: false, bptc: false }, maxTexture: 0 };
  const webgl2 = typeof WebGL2RenderingContext !== 'undefined' ? gl instanceof WebGL2RenderingContext : !!gl.isWebGL2;
  const bc = Object.fromEntries(Object.entries(BC_EXTENSIONS).map(([k, name]) => [k, !!gl.getExtension(name)]));
  let renderer = '';
  try {
    const dbg = gl.getExtension('WEBGL_debug_renderer_info');
    renderer = String(gl.getParameter(dbg ? dbg.UNMASKED_RENDERER_WEBGL : gl.RENDERER) ?? '');
  } catch { /* some webviews refuse the debug info */ }
  return { webgl2, renderer, software: SOFTWARE.test(renderer), bc, maxTexture: Number(gl.getParameter(gl.MAX_TEXTURE_SIZE)) || 0 };
}

/** The extensions a BC format needs (by a DXGI-style name, "BC7_srgb_block", or a KTX2 vkFormat number). */
export function bcNeeds(format) {
  const f = typeof format === 'number' ? VK[format]?.name ?? '' : String(format ?? '');
  const srgb = /srgb/i.test(f);
  if (/bc1/i.test(f)) return srgb ? ['s3tc', 's3tcSrgb'] : ['s3tc'];
  if (/bc[45]/i.test(f)) return ['rgtc'];
  if (/bc7/i.test(f)) return ['bptc'];
  return null;
}
/** Whether the GPU takes a BC format as it is. */
export const gpuTakes = (gpu, format) => { const n = bcNeeds(format); return !!n && n.every((k) => gpu?.bc?.[k]); };

/** The file a texture loads from: the BCn file when the GPU takes its format, else the RGBA picture. */
export function pickSource(src, gpu) {
  if (!src) return null;
  if (src.bc && (src.format ? gpuTakes(gpu, src.format) : true) && Object.values(gpu?.bc ?? {}).some(Boolean)) {
    return { kind: 'bc', path: src.bc, fallback: src.image };
  }
  if (src.image) return { kind: 'image', path: src.image, fallback: null };
  if (src.bc) return { kind: 'bc', path: src.bc, fallback: null };
  return null;
}

// KTX2 vkFormats of the character set, with three.js's compressed formats
const VK = {
  131: { name: 'BC1_RGB_unorm', three: THREE.RGB_S3TC_DXT1_Format, block: 8 },
  132: { name: 'BC1_RGB_srgb', three: THREE.RGB_S3TC_DXT1_Format, block: 8, srgb: true },
  133: { name: 'BC1_RGBA_unorm', three: THREE.RGBA_S3TC_DXT1_Format, block: 8 },
  134: { name: 'BC1_RGBA_srgb', three: THREE.RGBA_S3TC_DXT1_Format, block: 8, srgb: true },
  139: { name: 'BC4_unorm', three: THREE.RED_RGTC1_Format, block: 8 },
  141: { name: 'BC5_unorm', three: THREE.RED_GREEN_RGTC2_Format, block: 16 },
  145: { name: 'BC7_unorm', three: THREE.RGBA_BPTC_Format, block: 16 },
  146: { name: 'BC7_srgb', three: THREE.RGBA_BPTC_Format, block: 16, srgb: true },
};
export const KTX2_FORMATS = VK;

/** A KTX2 file (BCn, no supercompression) -> {vkFormat, width, height, levels: [{data, width, height}] largest first}.
 *  Throws on anything else, so the caller falls back to the picture. */
export function parseKtx2(buf) {
  const u8 = new Uint8Array(buf);
  const id = [0xab, 0x4b, 0x54, 0x58, 0x20, 0x32, 0x30, 0xbb, 0x0d, 0x0a, 0x1a, 0x0a];
  if (u8.length < 80 || id.some((b, i) => u8[i] !== b)) throw new Error('ktx2: not a KTX2 file');
  const dv = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
  const vkFormat = dv.getUint32(12, true), width = dv.getUint32(20, true), height = dv.getUint32(24, true);
  const depth = dv.getUint32(28, true), layers = dv.getUint32(32, true), faces = dv.getUint32(36, true);
  const levelCount = Math.max(1, dv.getUint32(40, true)), scheme = dv.getUint32(44, true);
  const fmt = VK[vkFormat];
  if (!fmt) throw new Error(`ktx2: format ${vkFormat} is not a character-art BC format`);
  if (scheme !== 0) throw new Error(`ktx2: supercompression ${scheme} is not supported`);
  if (depth > 1 || layers > 1 || faces !== 1) throw new Error('ktx2: only 2D textures');
  if (80 + levelCount * 24 > u8.length) throw new Error('ktx2: level index past the end');
  const levels = [];
  for (let i = 0; i < levelCount; i++) {
    const off = Number(dv.getBigUint64(80 + i * 24, true)), len = Number(dv.getBigUint64(88 + i * 24, true));
    const w = Math.max(1, width >> i), h = Math.max(1, height >> i);
    const want = Math.ceil(w / 4) * Math.ceil(h / 4) * fmt.block;
    if (off + len > u8.length || len < want) throw new Error(`ktx2: level ${i} is short (${len} < ${want})`);
    levels.push({ data: new Uint8Array(u8.buffer, u8.byteOffset + off, want), width: w, height: h });
  }
  return { vkFormat, format: fmt, width, height, levels };
}

/** Texture settings of the character art: game UVs start top-left (no flip), they repeat (the haircap's 8x8 scale). */
function settle(t, { srgb, maxAnisotropy = 1, clampEdge = false }) {
  t.flipY = false;
  t.colorSpace = srgb ? THREE.SRGBColorSpace : THREE.NoColorSpace;
  t.wrapS = t.wrapT = clampEdge ? THREE.ClampToEdgeWrapping : THREE.RepeatWrapping;
  t.anisotropy = clampEdge ? 1 : Math.min(4, maxAnisotropy);
  t.needsUpdate = true;
  return t;
}

/** A KTX2 file -> a three CompressedTexture. */
export function compressedTexture(buf, opts) {
  const k = parseKtx2(buf);
  const t = new THREE.CompressedTexture(k.levels, k.width, k.height, k.format.three, THREE.UnsignedByteType);
  // a level chain that stops early cannot be sampled trilinearly
  const full = k.levels.length >= Math.floor(Math.log2(Math.max(k.width, k.height))) + 1;
  t.minFilter = full ? THREE.LinearMipmapLinearFilter : THREE.LinearFilter;
  t.magFilter = THREE.LinearFilter;
  t.generateMipmaps = false;
  return settle(t, { ...opts, srgb: opts.srgb || !!k.format.srgb });
}

/** A picture (PNG/WebP bytes) -> a three Texture from an ImageBitmap (no premultiply, no colour conversion). */
export async function imageTexture(bytes, opts) {
  const blob = bytes instanceof Blob ? bytes : new Blob([bytes]);
  const bmp = await createImageBitmap(blob, { imageOrientation: 'none', premultiplyAlpha: 'none', colorSpaceConversion: 'none' });
  const t = new THREE.Texture(bmp);
  t.userData.bitmap = bmp;
  if (opts.clampEdge) { t.generateMipmaps = false; t.minFilter = THREE.LinearFilter; t.magFilter = THREE.LinearFilter; }
  return settle(t, opts);
}

/** A colour gradient made here (a mod colour drawn exactly later: Color -> Tips), 256 x 1 from linear RGB stops. */
export function gradientTexture(stops) {
  const n = 256, data = new Uint8Array(n * 4);
  const s = stops.length ? stops : [[1, 1, 1]];
  for (let i = 0; i < n; i++) {
    const x = (i / (n - 1)) * (s.length - 1), a = Math.floor(x), b = Math.min(s.length - 1, a + 1), f = x - a;
    for (let k = 0; k < 3; k++) {
      const lin = s[a][k] * (1 - f) + s[b][k] * f;
      const v = lin <= 0.0031308 ? 12.92 * lin : 1.055 * Math.pow(lin, 1 / 2.4) - 0.055;
      data[i * 4 + k] = Math.round(Math.min(1, Math.max(0, v)) * 255);
    }
    data[i * 4 + 3] = 255;
  }
  const t = new THREE.DataTexture(data, n, 1, THREE.RGBAFormat, THREE.UnsignedByteType);
  t.generateMipmaps = false; t.minFilter = THREE.LinearFilter; t.magFilter = THREE.LinearFilter;
  return settle(t, { srgb: true, clampEdge: true });
}

/** A 1x1 white texture (a material without an albedo still needs the map's UVs). */
export function whiteTexture() {
  const t = new THREE.DataTexture(new Uint8Array([255, 255, 255, 255]), 1, 1, THREE.RGBAFormat, THREE.UnsignedByteType);
  return settle(t, { srgb: true });
}

/** The GPU memory a texture takes, near enough to budget with: its levels' bytes (a picture's mip chain is a third more). */
export function textureBytes(t) {
  if (!t) return 0;
  if (t.isCompressedTexture) return (t.mipmaps ?? []).reduce((a, m) => a + (m?.data?.byteLength ?? 0), 0);
  if (t.isDataTexture) return t.image?.data?.byteLength ?? 0;
  const w = t.image?.width ?? 0, h = t.image?.height ?? 0;
  return Math.round(w * h * 4 * (t.generateMipmaps === false ? 1 : 4 / 3));
}

/** Frees a texture and the ImageBitmap behind it. */
export function disposeTexture(t) {
  t.dispose();
  t.userData.bitmap?.close?.();
}
