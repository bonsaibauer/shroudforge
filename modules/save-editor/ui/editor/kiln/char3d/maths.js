// SPDX-License-Identifier: MIT
// The character view's maths, with no three.js and no DOM, so unit tests run it as it is (unit/char3d-maths.test.ts).
//
// Material rules: the game's G-buffer fragment shader (renderer/renderer.gpc Model_GBuffer_GpuCulling2_Instanced and the
// Model_Visibility_{Discard,HashedAlpha} shaders, client 27410447), read in dev33/out/char-preview-study/REPORT.md 3.6.
// The GLSL in material.js does the same steps; a browser test (tests/char3d.spec.ts) draws known inputs through that GLSL
// and compares the pixels with these functions.
//   1. tint: T = sum over the enabled bits i of (colour_i, 1) * mask_i; if T.w > 0, albedo *= saturate(1 - T.w) + T.rgb
//   2. instance colour (RenderInstanceData +32, sRGB-decoded; none = white) multiplies the albedo
//   3. vertex colour by multiplyAlbedoVertexColorChannelSwizzle: 0 = rgb, 1..4 = one channel (x..w), else none
//   4. EnableGradientMap with a gradient bound: albedo = gradient(albedo.r, 0.5).rgb
//   5. params map: x metalness, y roughness, z AO (SampleAo), w reflectance when constantReflectance < 0
//   6. alpha: Discard pipelines drop alpha * (1 - transparency) < 0.5; HashedAlpha drops alpha < 0.5 * clamp(hash, 0.1, 1)

// ---- colour spaces ----
export const srgbToLinear = (c) => (c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4));
export const linearToSrgb = (c) => (c <= 0.0031308 ? 12.92 * c : 1.055 * Math.pow(c, 1 / 2.4) - 0.055);
export const clamp01 = (x) => Math.min(1, Math.max(0, x));

/** A creator colour as the game's instance carries it (RenderInstanceData +96/+100/+104): RGBA8 bytes, read by the shader
 *  as bytes / 255 with no conversion. `linear` is CustomizationColorResource.color (times its intensity). The study's
 *  tile test fits the bytes holding the colour as it is ('linear'); 'srgb' (bytes = sRGB-encoded) and 'decode' are the
 *  other readings, kept for the fidelity test (study 4.2 item 4). */
export function tintBytes(linear, packing = 'linear') {
  if (!linear) return [1, 1, 1];
  return [0, 1, 2].map((i) => {
    const x = clamp01(Number(linear[i]) || 0);
    const v = packing === 'srgb' ? linearToSrgb(x) : packing === 'decode' ? srgbToLinear(x) : x;
    return Math.round(v * 255) / 255;
  });
}

/** Step 1, the albedo tint. `albedo` rgb (linear), `masks` [m0, m1, m2] (0..1), `colours` [[r,g,b] x 3], `bits` the
 *  material's albedoTintShaderData[0].enableLayerBitMask (1 skin, 2 eyebrows, 4 eyes). */
export function tintAlbedo(albedo, masks, colours, bits) {
  let tr = 0, tg = 0, tb = 0, tw = 0;
  for (let i = 0; i < 3; i++) {
    if (!((bits >> i) & 1)) continue;
    const m = masks[i] ?? 0, c = colours[i] ?? [1, 1, 1];
    tr += c[0] * m; tg += c[1] * m; tb += c[2] * m; tw += m;
  }
  if (!(tw > 0)) return albedo.slice(0, 3);
  const k = clamp01(1 - tw);
  return [albedo[0] * (k + tr), albedo[1] * (k + tg), albedo[2] * (k + tb)];
}

/** Step 3: the factor a vertex colour multiplies the albedo with. 0 = its rgb, 1..4 = one channel (x, y, z, w) on all
 *  three, anything else (the character set's 255) = none. */
export function vertexColourFactor(colour, swizzle) {
  if (swizzle === 0) return [colour[0], colour[1], colour[2]];
  if (swizzle >= 1 && swizzle <= 4) { const v = colour[swizzle - 1]; return [v, v, v]; }
  return [1, 1, 1];
}

/** Step 4: the coordinate into the 256x1 colour gradient (its red channel, clamped), and the lookup of a gradient given as
 *  RGB rows (linear) with the GPU's linear filtering and clamp-to-edge (texel centres at (i + 0.5) / n). */
export const gradientCoord = (albedo) => clamp01(albedo[0]);
export function sampleGradient(rows, u) {
  const n = rows.length;
  const x = clamp01(u) * n - 0.5;
  const i0 = Math.max(0, Math.min(n - 1, Math.floor(x)));
  const i1 = Math.max(0, Math.min(n - 1, i0 + 1));
  const f = Math.min(1, Math.max(0, x - Math.floor(x)));
  if (x < 0) return rows[0].slice(0, 3);
  return [0, 1, 2].map((k) => rows[i0][k] * (1 - f) + rows[i1][k] * f);
}

/** The whole albedo path (steps 1 to 4) for one texel, as the GLSL does it; the browser test compares against this. */
export function shadeAlbedo({ albedo, masks = [0, 0, 0], colours = [], bits = 0, instance = null, vertexColour = [1, 1, 1, 1], swizzle = 255, gradient = null, flat = null }) {
  let a = tintAlbedo(albedo, masks, colours, bits);
  if (instance) a = a.map((v, i) => v * srgbToLinear(instance[i]));
  const vc = vertexColourFactor(vertexColour, swizzle);
  a = a.map((v, i) => v * vc[i]);
  if (gradient) a = sampleGradient(gradient, gradientCoord(a));
  else if (flat) a = a.map((v, i) => v * flat[i]);
  return a;
}

/** Step 6, the Discard pipelines: does a texel stay? */
export const alphaTestKeeps = (alpha, transparency = 0) => alpha * (1 - transparency) >= 0.5;
/** Step 6, HashedAlpha: the share of samples that stay for a texel of this alpha, over the hash (uniform in 0..1): the
 *  threshold is 0.5 * clamp(h, 0.1, 1), so alpha < 0.05 never stays, alpha >= 0.5 always does, and in between 2 * alpha
 *  do. The game's TAA averages that share over frames; the view draws it as the blend factor of a second, blended pass
 *  (the first, opaque pass keeps alpha >= 0.5). */
export function hashedCoverage(alpha) {
  if (!(alpha >= 0.05)) return 0;
  if (alpha >= 0.5) return 1;
  return 2 * alpha;
}
/** The hashed test itself, for one hash value. */
export const hashedKeeps = (alpha, hash) => alpha >= 0.5 * Math.min(1, Math.max(0.1, hash));

/** Step 5, reflectance -> three's specularIntensity: F0 = 0.16 * r^2 (r = 0.5 gives 0.04), and three's F0 at ior 1.5 is
 *  0.04 * specularIntensity. */
export const reflectanceToSpecularIntensity = (r) => Math.max(0, Math.min(1 / 0.04, (0.16 * r * r) / 0.04));

// ---- cameras ----
const RAD = Math.PI / 180;

/** The editor's views (LookViewport.jsx VIEWS) -> the creator's cameras (FbUiCustomizationViews, pregame set). Other names
 *  in the art's view table (hairView, beardView, hairColorView, presetView) are used as they are. */
export const VIEW_NAMES = { body: 'fullBody', head: 'head', eyes: 'eyeColorView' };

/** The creator's yaw is mirrored in three.js's right-handed space: only -1 puts the ponytail and the turn of the head where
 *  the game's tiles show them (study 4.2 item 3, spike job 1219-013507). */
export const YAW_SIGN = -1;

/** The preset tiles' framing against `presetView` (fov 30, distance 2.2, lookAt y 1.47): fitted on the PC by silhouette
 *  overlap with the game's tiles (dev33/out/char3d-renderer REPORT.md, tests/char3d-real.spec.ts): the fov narrowed by
 *  1.03 and the camera 0.10 m lower (the head higher in the frame), IoU 0.83-0.91 on p01/p02/p05 against 0.70-0.78 at
 *  the study's first guess (1.28, 0). Lane 6 refits them over all 25 tiles. */
export const TILE_ZOOM = 1.03;
export const TILE_LIFT = -0.1;

/** How far the player may zoom a view: a factor on the creator's camera distance. */
export const ZOOM_MIN = 0.55;
export const ZOOM_MAX = 1.35;
export const clampZoom = (z) => Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, Number.isFinite(z) ? z : 1));

/**
 * A creator camera (FbUiCharacterView: lookAt {x,y,z}, distance, pitch, yaw, fov in degrees; the game's left-handed space,
 * the character facing +z) -> a three.js camera {position, target, fov} in the view's right-handed space (x mirrored, as
 * the geometry is). Options: `centre` drops the lookAt's x and z (the creator shifts its character left to make room for
 * its menu; the launcher's stage is its own box), `zoom` scales the distance, `height` is the body's height factor (a
 * taller body: the head views follow the head, the body view steps back), `fovScale` narrows the fov (the tile framing:
 * 1 / TILE_ZOOM), `lift` raises the target in metres (the tile framing's head-higher offset, fitted in lane 6).
 */
export function creatorCamera(view, { centre = true, zoom = 1, height = 1, fovScale = 1, lift = 0, yawSign = YAW_SIGN } = {}) {
  const yaw = view.yaw * RAD * yawSign, pitch = view.pitch * RAD;
  const fwd = [Math.sin(yaw) * Math.cos(pitch), -Math.sin(pitch), Math.cos(yaw) * Math.cos(pitch)];
  const h = height > 0 ? height : 1;
  const full = (view.fov ?? 30) >= 20;  // a full-body view keeps the whole body; the close views follow the head
  const tx = centre ? 0 : view.lookAt.x, tz = centre ? 0 : view.lookAt.z;
  const ty = (full ? view.lookAt.y * Math.max(1, h) : view.lookAt.y * h) + lift;
  const d = view.distance * zoom * (full ? Math.max(1, h) : 1);
  const pos = [tx - fwd[0] * d, ty - fwd[1] * d, tz - fwd[2] * d];
  const fov = 2 * Math.atan(Math.tan(((view.fov ?? 30) * RAD) / 2) * fovScale) / RAD;
  return { position: [-pos[0], pos[1], pos[2]], target: [-tx, ty, tz], fov };
}

/** The tile camera: `presetView` framed as the game's preset tiles (TILE_ZOOM, TILE_LIFT). */
export const tileCamera = (presetView, { zoom = TILE_ZOOM, lift = TILE_LIFT } = {}) =>
  creatorCamera(presetView, { centre: true, fovScale: 1 / zoom, lift });

/** Linear interpolation of two cameras, eased (the creator glides between its views). */
export function mixCamera(a, b, t) {
  const e = t <= 0 ? 0 : t >= 1 ? 1 : t * t * (3 - 2 * t);
  const m = (x, y) => x + (y - x) * e;
  return { position: a.position.map((v, i) => m(v, b.position[i])), target: a.target.map((v, i) => m(v, b.target[i])), fov: m(a.fov, b.fov) };
}

// ---- matrices (column-major 4x4 Float64 arrays, as three.js's Matrix4.elements) ----
export const identity = () => [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
export function mul(a, b) {
  const o = new Array(16);
  for (let c = 0; c < 4; c++) for (let r = 0; r < 4; r++) {
    o[c * 4 + r] = a[r] * b[c * 4] + a[4 + r] * b[c * 4 + 1] + a[8 + r] * b[c * 4 + 2] + a[12 + r] * b[c * 4 + 3];
  }
  return o;
}
/** Inverse of an affine matrix (rotation x scale, then translation). */
export function invertAffine(m) {
  const [a, b, c, , d, e, f, , g, h, i] = m;  // columns: (a b c) (d e f) (g h i)
  const det = a * (e * i - f * h) - d * (b * i - c * h) + g * (b * f - c * e);
  if (!det) throw new Error('a joint matrix has no inverse');
  const k = 1 / det;
  const r = [
    (e * i - f * h) * k, (c * h - b * i) * k, (b * f - c * e) * k, 0,
    (f * g - d * i) * k, (a * i - c * g) * k, (c * d - a * f) * k, 0,
    (d * h - e * g) * k, (b * g - a * h) * k, (a * e - b * d) * k, 0,
    0, 0, 0, 1,
  ];
  const [tx, ty, tz] = [m[12], m[13], m[14]];
  r[12] = -(r[0] * tx + r[4] * ty + r[8] * tz);
  r[13] = -(r[1] * tx + r[5] * ty + r[9] * tz);
  r[14] = -(r[2] * tx + r[6] * ty + r[10] * tz);
  return r;
}
/** Translation, rotation (quaternion x, y, z, w) and scale -> a matrix. */
export function compose(t = [0, 0, 0], q = [0, 0, 0, 1], s = [1, 1, 1]) {
  const [x, y, z, w] = q;
  const x2 = x + x, y2 = y + y, z2 = z + z;
  const xx = x * x2, xy = x * y2, xz = x * z2, yy = y * y2, yz = y * z2, zz = z * z2, wx = w * x2, wy = w * y2, wz = w * z2;
  return [
    (1 - (yy + zz)) * s[0], (xy + wz) * s[0], (xz - wy) * s[0], 0,
    (xy - wz) * s[1], (1 - (xx + zz)) * s[1], (yz + wx) * s[1], 0,
    (xz + wy) * s[2], (yz - wx) * s[2], (1 - (xx + yy)) * s[2], 0,
    t[0], t[1], t[2], 1,
  ];
}
/** A matrix in the game's left-handed space -> the view's (x mirrored): S M S with S = diag(-1, 1, 1). */
export function mirrorMatrix(m) {
  const s = [-1, 1, 1, 1];
  return m.map((v, k) => v * s[k % 4] * s[Math.floor(k / 4)]);
}
/** A keen::Matrix43 as the art may carry it, 12 floats: the columns x, y, z, then the translation -> a 4x4. */
export const matrix43 = (a) => [a[0], a[1], a[2], 0, a[3], a[4], a[5], 0, a[6], a[7], a[8], 0, a[9], a[10], a[11], 1];
const as4 = (m) => (m.length === 12 ? matrix43(m) : m.slice(0, 16));

/**
 * The still pose's skin matrices, one per joint: global(pose) x inverse bind, which the skinning applies to the bound mesh.
 * `skeleton` {parents: [i | -1 | 65535], inverseBind: [[16 or 12 floats] per joint]}; `pose` one of
 *   {local: [{t, r, s} | [16 floats]] per joint}   parent-relative (the clip's sample),
 *   {global: [[16 floats]] per joint}              model space,
 *   {skin: [[16 floats]] per joint}                already global x inverse bind.
 * No pose: the bind pose (identity skin matrices). Matrices are column-major (three.js's order).
 */
export function skinMatrices(skeleton, pose) {
  const n = skeleton?.parents?.length ?? skeleton?.inverseBind?.length ?? 0;
  if (!pose) return Array.from({ length: n }, identity);
  if (pose.skin) return pose.skin.map(as4);
  let global = pose.global?.map(as4);
  if (!global) {
    global = new Array(n);
    for (let i = 0; i < n; i++) {
      const j = pose.local[i];
      const local = Array.isArray(j) ? as4(j) : compose(j?.t, j?.r, j?.s);
      const p = skeleton.parents[i];
      if (p == null || p < 0 || p === 0xffff) global[i] = local;
      else {
        if (!(p < i)) throw new Error(`joint ${i}'s parent ${p} comes after it`);
        global[i] = mul(global[p], local);
      }
    }
  }
  return global.map((g, i) => mul(g, as4(skeleton.inverseBind[i])));
}

/** Applies skin matrices to one bound vertex (the GPU's linear blend skinning; used by tests and bounds). */
export function skinPoint(p, joints, weights, skin) {
  const o = [0, 0, 0];
  for (let k = 0; k < joints.length; k++) {
    const w = weights[k];
    if (!(w > 0)) continue;
    const m = skin[joints[k]];
    o[0] += w * (m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12]);
    o[1] += w * (m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13]);
    o[2] += w * (m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14]);
  }
  return o;
}

// ---- half floats ----
/** IEEE 754 binary16 -> number (geometry streams may carry f16 UVs and morph deltas, as the game does). */
export function halfToFloat(h) {
  const s = h & 0x8000 ? -1 : 1, e = (h >> 10) & 0x1f, f = h & 0x3ff;
  if (e === 0) return s * f * 2 ** -24;
  if (e === 31) return f ? NaN : s * Infinity;
  return s * (1 + f / 1024) * 2 ** (e - 15);
}
