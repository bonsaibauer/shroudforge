// SPDX-License-Identifier: MIT
// Reading the character art (Game art kind `character`) and the look to draw into plain arrays, with no three.js and no
// DOM. Two inputs:
//   - the art: dev33/out/char3d-art/FORMAT.md format 1 (index.json, geo/<modelId>.bin, tex/<texId>.ktx2|.webp,
//     grad/<colorId>.webp), already in the view's right-handed space (x mirrored, counter-clockwise fronts). The study
//     spike's scene.json (tools/charpreview/extract.py: one look, a .bin per submesh, posed, morphs baked) is read too, for
//     the PC's side-by-side checks against the game's tiles.
//   - the look: LookViewport's `scene.model` (lane char3d-parts look-parts.js resolveModel: parts by the index's model
//     keys, morph flags, tint bytes, gradient files, body scale), read by normaliseDraw into "the draw".
import { halfToFloat } from './maths.js';

/** The art's format this file reads (FORMAT.md section 7: a different major is refused). */
export const FORMAT_MAJOR = 1;

// a stream's element types: FORMAT.md's names, and the spike's Python struct codes (a trailing n = normalised)
const TYPES = {
  f32: Float32Array, u32: Uint32Array, i32: Int32Array, u16: Uint16Array, i16: Int16Array, u8: Uint8Array, i8: Int8Array, f16: Uint16Array,
  f: Float32Array, I: Uint32Array, i: Int32Array, H: Uint16Array, h: Int16Array, B: Uint8Array, b: Int8Array, e: Uint16Array,
};
const HALF = new Set(['f16', 'e']);
const NORM_MAX = new Map([[Uint8Array, 255], [Uint16Array, 65535], [Uint32Array, 4294967295], [Int8Array, 127], [Int16Array, 32767], [Int32Array, 2147483647]]);
/** Components per vertex of each vertex stream. */
export const ITEM_SIZE = { position: 3, normal: 3, tangent: 4, uv: 2, color: 4, joints: 4, weights: 4 };

/** A stream entry -> {offset, values, type, normalized}: FORMAT.md's {offset, count, type, size, normalized} (count =
 *  elements, values = count x size) or the spike's [byteOffset, values, fmt]. */
function streamOf(entry, name) {
  if (Array.isArray(entry) && entry.length >= 3) {
    const fmt = String(entry[2]);
    const normalized = fmt.endsWith('n');
    return { offset: entry[0], values: entry[1], type: normalized ? fmt.slice(0, -1) : fmt, normalized, size: null };
  }
  if (entry && typeof entry === 'object') {
    const size = Number(entry.size ?? 1);
    return { offset: entry.offset, values: Number(entry.count) * size, type: String(entry.type), normalized: !!entry.normalized, size };
  }
  throw new Error(`${name}: bad stream entry`);
}

/** One stream of a geometry file as a flat typed array (float16 and normalised integers become Float32Array). */
export function readStream(buf, entry, name = 'stream') {
  const st = streamOf(entry, name);
  const T = TYPES[st.type];
  if (!T) throw new Error(`${name}: unknown stream type ${st.type}`);
  const size = T.BYTES_PER_ELEMENT;
  const { offset: off, values: count } = st;
  if (!Number.isInteger(off) || !Number.isInteger(count) || off < 0 || count < 0 || off % size || off + count * size > buf.byteLength) {
    throw new Error(`${name}: stream at ${off}, ${count} x ${st.type} is outside the file (${buf.byteLength} bytes)`);
  }
  const ab = buf instanceof ArrayBuffer ? buf : buf.buffer;
  const at = (buf instanceof ArrayBuffer ? 0 : buf.byteOffset) + off;
  // an aligned view where possible; a copy when the file's offset isn't aligned for the type
  const raw = at % size === 0 ? new T(ab, at, count) : new T(ab.slice(at, at + count * size));
  if (HALF.has(st.type)) { const o = new Float32Array(count); for (let i = 0; i < count; i++) o[i] = halfToFloat(raw[i]); return o; }
  if (st.normalized && NORM_MAX.has(T)) {
    const max = NORM_MAX.get(T), o = new Float32Array(count);
    for (let i = 0; i < count; i++) o[i] = Math.max(-1, raw[i] / max);
    return o;
  }
  return raw;
}

/**
 * One vertex group (FORMAT.md `Group`: {vertexCount, streams, morphs}) -> {vertexCount, position, normal?, tangent?, uv?,
 * color?, joints?, weights?, morphs: {shape: deltas}}. Checks every stream's length and every joint against its range, so
 * a bad file stops here with a reason instead of drawing garbage.
 */
export function parseGroup(buf, group, { jointCount = Infinity } = {}) {
  const streams = group?.streams ?? {};
  if (!streams.position) throw new Error('geometry: no position stream');
  const out = { morphs: {} };
  for (const [name, entry] of Object.entries(streams)) if (name in ITEM_SIZE) out[name] = readStream(buf, entry, name);
  for (const [name, entry] of Object.entries(group.morphs ?? {})) out.morphs[name] = Float32Array.from(readStream(buf, entry, `blend shape ${name}`));
  const n = group.vertexCount ?? out.position.length / 3;
  if (!Number.isInteger(n) || out.position.length !== n * 3) throw new Error(`geometry: position has ${out.position.length} values for ${n} vertices`);
  out.vertexCount = n;
  for (const [name, k] of Object.entries(ITEM_SIZE)) {
    if (out[name] && out[name].length !== n * k) throw new Error(`geometry: ${name} has ${out[name].length} values for ${n} vertices`);
  }
  for (const [name, d] of Object.entries(out.morphs)) {
    if (d.length !== n * 3) throw new Error(`geometry: blend shape ${name} has ${d.length} values for ${n} vertices`);
  }
  if (out.joints || out.weights) {
    if (!out.joints || !out.weights) throw new Error('geometry: joints without weights');
    const j = out.joints instanceof Uint16Array || out.joints instanceof Uint8Array ? out.joints : Uint16Array.from(out.joints);
    for (let i = 0; i < j.length; i++) if (j[i] >= jointCount && out.weights[i] > 0) throw new Error(`geometry: joint ${j[i]} past ${jointCount} joints`);
    out.joints = j;
  }
  return out;
}

/** A submesh's triangle list (u16 or u32, local to its group), checked against the group's vertex count. */
export function parseIndex(buf, entry, vertexCount, name = 'index') {
  const index = readStream(buf, entry, name);
  if (!(index instanceof Uint16Array || index instanceof Uint32Array)) throw new Error(`geometry: ${name} is not u16 or u32`);
  if (index.length % 3) throw new Error(`geometry: ${name} count is not a multiple of 3`);
  for (let i = 0; i < index.length; i++) if (index[i] >= vertexCount) throw new Error(`geometry: ${name} ${index[i]} past ${vertexCount} vertices`);
  return index;
}

/** The spike's per-submesh file (all streams in one table, the index among them) -> parseGroup's result plus `index`. */
export function parseGeometry(buf, streams, { jointCount = Infinity } = {}) {
  const g = parseGroup(buf, { streams }, { jointCount });
  if (!streams.index) throw new Error('geometry: no index stream');
  g.index = parseIndex(buf, streams.index, g.vertexCount);
  return g;
}

// ---- the art index ----

/** PbrMaterialFlags and the submesh's render flags (RenderMaterialFlagMask) as one set. */
export const materialFlags = (m) => new Set([...(m?.renderFlags ?? []), ...(m?.pbrFlags ?? [])]);

/** keen::PbrMaterialFlags by bit (the block's `flags`, the spike's extract.py PBR_FLAGS). */
export const PBR_FLAGS = ['EnableDissolve', 'EnableHashedAlpha', 'EnableGradientMap', 'SampleAo', 'SampleOpacity', 'EnableContactShadows',
  'EnableAnisotropicSpecular', 'FlipBackfaceNormals', 'MultiplyAlphaByVertexAlpha', 'DisableFrostShader', 'DisableSnowShader',
  'DisableWetnessShader', 'EnableFrostShaderGlitter', 'LegacyTranslucency', 'FoliageTranslucency'];
const layer0 = (v) => (Array.isArray(v) ? v[0] : v);  // a block field per layer
const fin = (...xs) => xs.find((x) => typeof x === 'number' && Number.isFinite(x));
const pairOf = (v) => {
  if (Array.isArray(v) && v.length >= 2 && typeof v[0] === 'number' && typeof v[1] === 'number' && Number.isFinite(v[0]) && Number.isFinite(v[1])) return [v[0], v[1]];
  if (v && typeof v === 'object' && Number.isFinite(v.x) && Number.isFinite(v.y)) return [v.x, v.y];
  return null;
};

/**
 * A material record -> the one material.js reads: {guid, name, pbrFlags, renderFlags, tintBits, texCoordScaling,
 * constantReflectance, multiplyAlbedoVertexColorChannelSwizzle, anisotropyStrength, maps}. FORMAT.md keeps the render
 * flags on the submesh (`flags`) and the PBR flags on the material (`flags`); the spike has both on the material. Where
 * the index's own field is empty or null, the decoded `block` (every field per layer: layer 0 is the one drawn) gives it.
 */
export function materialDesc(m, submeshFlags = null) {
  if (!m) return { pbrFlags: [], renderFlags: submeshFlags ?? [], maps: {} };
  if (m.pbrFlags || m.renderFlags) {
    return submeshFlags?.length ? { ...m, renderFlags: [...new Set([...(m.renderFlags ?? []), ...submeshFlags])] } : m;
  }
  const b = m.block ?? {};
  const bits = typeof b.flags === 'number' ? b.flags : null;
  const pbrFlags = Array.isArray(m.flags) && m.flags.length ? m.flags : bits != null ? PBR_FLAGS.filter((_, i) => (bits >>> i) & 1) : [];
  const scale = pairOf(m.texCoordScaling) ?? pairOf(Array.isArray(b.texCoordScaling) ? b.texCoordScaling[0] : b.texCoordScaling);
  return {
    guid: m.guid, name: m.name, effect: m.effect, pbrFlags, renderFlags: submeshFlags ?? [],
    tintBits: fin(m.tintBits, b.albedoTintShaderData?.[0]?.enableLayerBitMask, 0),
    texCoordScaling: scale && scale[0] > 0 && scale[1] > 0 ? scale : [1, 1],
    constantReflectance: fin(m.constantReflectance, layer0(b.constantReflectance), 0.5),
    multiplyAlbedoVertexColorChannelSwizzle: fin(m.albedoVertexColorSwizzle, m.multiplyAlbedoVertexColorChannelSwizzle, b.multiplyAlbedoVertexColorChannelSwizzle, 255),
    anisotropyStrength: fin(m.anisotropyStrength, layer0(b.anisotropyStrength), b.anisotropy, 0),
    maps: m.maps ?? {},
  };
}

/** A texture reference (an index texture id, a path, or a record) -> {bc, image, format, srgb}: `bc` the KTX2 file for a
 *  GPU that takes its format, `image` the 8-bit picture (FORMAT.md's WebP fallback, or a PNG). */
export function textureSource(ref, art) {
  if (!ref) return null;
  const t = typeof ref === 'string' ? (art?.textures?.[ref] ?? ref) : ref;
  if (typeof t === 'string') return /\.ktx2$/i.test(t) ? { bc: t, image: null, format: null, srgb: null } : { bc: null, image: t, format: null, srgb: null };
  const fb = t.fallback;
  return {
    bc: t.ktx2 ?? t.bc ?? null,
    image: (typeof fb === 'string' ? fb : fb?.file) ?? t.webp ?? t.png ?? t.image ?? t.file ?? null,
    format: t.vkFormat ?? t.format ?? null,
    srgb: typeof t.srgb === 'boolean' ? t.srgb : null,
  };
}

/** A creator view -> {lookAt: {x, y, z} in the game's space, distance, pitch, yaw, fov} (maths.js creatorCamera's input).
 *  FORMAT.md writes lookAt as [x, y, z] already mirrored (`mirrored: true`); the spike as the game's {x, y, z}. */
export function viewOf(v) {
  if (!v || typeof v !== 'object') return null;
  const a = v.lookAt;
  const lookAt = Array.isArray(a) ? { x: (v.mirrored ? -a[0] : a[0]) + 0, y: a[1], z: a[2] } : { x: a?.x ?? 0, y: a?.y ?? 0, z: a?.z ?? 0 };  // + 0: no -0
  return { lookAt, distance: v.distance, pitch: v.pitch ?? 0, yaw: v.yaw ?? 0, fov: v.fov ?? 30 };
}

/**
 * The art as the view reads it: {views, yawSign, skeletons, poses, models, materials, textures, posed}. Accepts FORMAT.md's
 * index and the spike's scene.json (its models are inline in its parts, already posed). Refuses another major format.
 */
export function normaliseArt(src) {
  if (!src || typeof src !== 'object') throw new Error('character art: no index');
  if (src.format != null && Math.trunc(Number(src.format)) !== FORMAT_MAJOR) {
    throw new Error(`can't draw here: the character art is format ${src.format}; this launcher reads format ${FORMAT_MAJOR}`);
  }
  const raw = src.views?.pregame ?? src.views?.characterCustomizationPregame ?? {};
  const views = Object.fromEntries(Object.entries(raw).map(([k, v]) => [k, viewOf(v)]).filter(([, v]) => v));
  const skeletons = { ...(src.skeletons ?? {}) };
  if (src.skeleton && !Object.keys(skeletons).length) skeletons.default = src.skeleton;
  const art = {
    views, yawSign: Number(src.yawSign) || -1, skeletons, poses: src.poses ?? {}, models: { ...(src.models ?? {}) },
    materials: src.materials ?? {}, textures: src.textures && !Array.isArray(src.textures) ? src.textures : {}, posed: !!src.posed,
  };
  if (Array.isArray(src.parts)) {
    for (const p of src.parts) art.models[p.modelGuid ?? p.model ?? p.slot] = { submeshes: p.submeshes, blendShapes: p.blendShapes ?? [] };
  }
  return art;
}

/** The still pose of a body (FORMAT.md section 6: a missing one is the bind pose) and the skeleton it moves. */
export function poseOf(art, gender) {
  const pose = art.poses?.[gender === 'female' ? 'female' : 'male'] ?? null;
  const ids = Object.keys(art.skeletons ?? {});
  const id = pose?.skeleton && art.skeletons[pose.skeleton] ? pose.skeleton : ids[0] ?? null;
  return { pose, skeletonId: id, skeleton: id ? art.skeletons[id] : null };
}

/** A skeleton's joint count. */
export const jointCountOf = (sk) => (sk ? Number(sk.jointCount ?? sk.parents?.length ?? sk.inverseBind?.length) || 0 : 0);

// ---- the draw ----

const tintOf = (c) => (Array.isArray(c) ? { linear: c } : c && typeof c === 'object' ? c : null);
const GUID = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const gradOf = (c) => {
  if (!c || typeof c !== 'object') return null;
  // a file: lane char3d-parts' 'grad/<id>.webp', FORMAT.md's {file}, the spike's gradientFile (its `gradient` is the
  // colour's gradient resource GUID, not a file)
  const file = c.gradientFile ?? (typeof c.gradient === 'string' ? (GUID.test(c.gradient) ? null : c.gradient) : c.gradient?.file ?? null);
  if (file) return { gradient: file };
  if (c.stops) return { stops: c.stops };
  if (c.bytes || c.linear) return { bytes: c.bytes, linear: c.linear };
  return null;
};

/** An item, preset or colour id as the index writes it (8 lower-case hex digits) from a number or hex text; null for none. */
export function hex8(v) {
  if (typeof v === 'number') return Number.isInteger(v) && v > 0 && v <= 0xffffffff ? (v >>> 0).toString(16).padStart(8, '0') : null;
  if (typeof v !== 'string' || !/^(0x)?[0-9a-f]{1,8}$/i.test(v.trim())) return null;
  const h = v.trim().replace(/^0x/i, '').toLowerCase().padStart(8, '0');
  return /^0+$/.test(h) ? null : h;
}

/** An item's own colours (FORMAT.md `items[].tints`: three RGB byte triples), or null when it has none. */
export function itemTints(t) {
  const byte = (b) => Number.isInteger(b) && b >= 0 && b <= 255;
  return Array.isArray(t) && t.length === 3 && t.every((x) => Array.isArray(x) && x.length >= 3 && x.slice(0, 3).every(byte)) ? t.map((x) => x.slice(0, 3)) : null;
}

/** A mod model's material mapping (`{ gltfMat: gameMatGuidOrName, "*": ... }`), or null when absent/empty. */
function materialsOf(v) {
  if (!v || typeof v !== 'object' || Array.isArray(v)) return null;
  const m = {};
  for (const [k, val] of Object.entries(v)) {
    if (typeof val === 'string' && val.trim()) m[k] = val.trim();
  }
  return Object.keys(m).length ? m : null;
}

/**
 * The look to draw -> "the draw": {gender, parts: [{slot, kind: 'game', model: the index's model key, morphs: {shape:
 * weight}, gradient: 'hair' | 'beard' | null, tint, tints?, fallback?} | {slot, kind: 'gltf', model: 'mod:<url>', url,
 * attach, materials?, morphs, gradient, tint, fallback?}], gltf: the mod parts among them, colours: {skin, eyebrows, eyes: {bytes} |
 * {linear}; hair, beard: {gradient} | {stops} | null}, shape: {height, width} | null, base: the files' prefix | null,
 * editor: the mod models' prefix (`urls.editor`) | null, preset: its id (hex) | null, mask: [flag] (the blend mask) |
 * null, gameItems: {hair, beard} (the game's own bytes under the look's layer, `scene.base`) for a part's fallback,
 * posed}. Reads lane char3d-parts' `scene.model` (parts' model {kind: 'game', key} | {kind: 'gltf', url, attach, materials?},
 * morphs [flag], colours with `bytes`, `eyeBrows`, `urls`) and the plain form above. `base` is the scene's `base` look.
 */
export function normaliseDraw(d, base = null) {
  if (!d || typeof d !== 'object') return null;
  const parts = [], gltf = [];
  for (const p of d.parts ?? []) {
    if (!p || p.hidden) continue;
    const m = p.model;
    const mod = m && typeof m === 'object' && m.kind === 'gltf';
    const key = mod ? null : m && typeof m === 'object' ? m.key : m;
    if (mod ? typeof m.url !== 'string' || !m.url : key == null) continue;
    const morphs = Array.isArray(p.morphs) ? Object.fromEntries(p.morphs.map((n) => [n, 1])) : { ...(p.morphs ?? {}) };
    const gradient = p.gradient !== undefined ? p.gradient : p.slot === 'beard' ? 'beard' : p.slot === 'hair' ? 'hair' : null;
    // whose colours the part takes: 'body' (the character's skin, eyebrow and eye) or 'item' (the starter clothes: the
    // item's own, `tints`, or none: never the skin's). A look without it: the armour slots are clothes.
    const tint = p.tint === 'item' || p.tint === 'body' ? p.tint : /^armour/i.test(String(p.slot ?? '')) ? 'item' : 'body';
    const tints = tint === 'item' ? itemTints(p.tints) : null;
    // the game's part to draw instead when this one can't be drawn, when the look names it (lane char3d-parts may)
    const fb = p.fallback && typeof p.fallback === 'object' && p.fallback.key != null ? { key: String(p.fallback.key), morphs: p.fallback.morphs ?? [] } : null;
    const common = { slot: p.slot, morphs, gradient, tint, ...(tints ? { tints } : {}), ...(fb ? { fallback: fb } : {}) };
    if (mod) {
      const mats = materialsOf(m.materials);
      const g = { ...common, kind: 'gltf', model: `mod:${m.url}`, url: m.url, attach: m.attach ?? null, ...(mats ? { materials: mats } : {}),
        // weighted to bones of the mod's own (drawn at rest), and the set's model, where a rigid one finds its bone
        ...(m.bones ? { bones: true } : {}), ...(typeof m.rig === 'string' && m.rig ? { rig: m.rig } : {}) };
      parts.push(g); gltf.push(g);
    } else parts.push({ ...common, kind: 'game', model: String(key) });
  }
  const c = d.colors ?? d.colours ?? {};
  const sc = Array.isArray(d.scale) ? d.scale : null;
  const gender = d.gender === 'female' ? 'female' : 'male';
  return {
    gender,
    parts, gltf,
    colours: { skin: tintOf(c.skin), eyebrows: tintOf(c.eyebrows ?? c.eyeBrows), eyes: tintOf(c.eyes), hair: gradOf(c.hair), beard: gradOf(c.beard) },
    shape: d.shape ?? (sc ? { height: sc[1], width: sc[0] } : null),
    base: d.urls?.art ?? d.base ?? null,
    editor: d.urls?.editor ?? null,
    preset: hex8(d.preset?.id ?? d.preset),
    mask: Array.isArray(d.mask) ? d.mask.map(String) : null,
    gameItems: { hair: hex8(base?.hair), beard: hex8(base?.beard) },
    posed: !!d.posed,
  };
}

/** The spike's scene.json carries one look; this is its draw (its morphs are baked into the positions). */
export function drawOfSpike(scene) {
  const c = scene.colours ?? {};
  return normaliseDraw({
    gender: scene.gender ?? 'male',
    parts: (scene.parts ?? []).map((p) => ({ slot: p.slot, model: p.modelGuid ?? p.model ?? p.slot, morphs: {} })),
    colours: { skin: c.skin?.linear ?? null, eyebrows: c.eyebrows?.linear ?? null, eyes: c.eyes?.linear ?? null, hair: c.hair, beard: c.beard },
    posed: !!scene.posed,
  });
}

/** Checks a draw against the art: the parts whose model the art has (and every mod part: its own file), and the ones it
 *  hasn't. */
export function partsToDraw(draw, art) {
  const ok = [], missing = [];
  for (const p of draw?.parts ?? []) (p.kind === 'gltf' || art.models[p.model] ? ok : missing).push(p);
  return { ok, missing };
}

// ---- the game's own part for a slot (what a part this view can't draw gives way to) ----

/** keen::BlendShapeFlags in the game's order (FORMAT.md `blendShapes`; look-parts.js BLEND_FLAGS). */
const JAWS = Array.from({ length: 16 }, (_, i) => `Jaw${String(i + 1).padStart(2, '0')}`);
export const BLEND_FLAGS = ['Female', 'Hat', 'Hood', ...JAWS, 'NoArmor', 'Shield', 'Tight', 'ArmsTight01', 'LegsBeltTight', 'LegsFeetTight', 'LegsFeetTight01'];
/** The most blend shapes one model instance takes (FORMAT.md rule 4). */
export const MAX_MORPHS = 4;

/** A slot's mask (FORMAT.md `partSlots`, rule 3): the index's entry, else the client's own table (look-parts.js slotMask). */
export function slotMaskOf(raw, slot, hides = []) {
  const e = Array.isArray(raw?.partSlots) ? raw.partSlots.find((x) => x && x.part === slot && Array.isArray(x.mask)) : null;
  const shield = (hides ?? []).includes('Shield') ? [] : ['Shield'];
  if (e) return e.shield === true ? [...e.mask, ...shield] : [...e.mask];
  switch (slot) {
    case 'hair': return ['Female', 'Hat', 'Hood'];
    case 'beard': return ['Female', ...JAWS];
    case 'armourUpperBody': return ['Female', 'Tight', 'ArmsTight01', ...shield];
    case 'armourArms': return ['Female', ...shield];
    case 'armourLowerBody': return ['Female', 'NoArmor', 'LegsBeltTight', 'LegsFeetTight', 'LegsFeetTight01'];
    default: return ['Female'];
  }
}

const sameSet = (a, b) => a.length === b.length && a.every((x) => b.includes(x));

/** A game item's model in a slot under a blend mask (FORMAT.md rules 3 and 4): {key, morphs}; key null when the game draws
 *  nothing there or the art lacks the model. */
export function gameModelOf(raw, item, slot, mask) {
  const have = slotMaskOf(raw, slot, item?.hideMask).filter((f) => mask.has(f));
  const e = (item?.visualModels ?? []).find((v) => v && sameSet(have, Array.isArray(v.mask) ? v.mask : []));
  const key = e ? e.model ?? null : item?.visualModel ?? null;
  const model = key ? raw.models?.[key] : null;
  if (!model) return { key: null, morphs: [] };
  const shapes = new Set(model.blendShapes ?? []);
  const order = Array.isArray(raw.blendShapes) && raw.blendShapes.length ? raw.blendShapes : BLEND_FLAGS;
  const at = (f) => { const i = order.indexOf(f); return i < 0 ? 1e3 : i; };
  return { key: String(key), morphs: have.filter((f) => shapes.has(f)).sort((a, b) => at(a) - at(b)).slice(0, MAX_MORPHS) };
}

/**
 * The game's own part for a slot of a draw, for a part this view can't draw (a mod's model that fails, a model file that is
 * missing or broken): the part's own `fallback` when the look names one, else as lane char3d-parts' resolver falls back
 * (look-parts.js: the game's bytes' item for the hair and the beard, then the preset's), under the draw's blend mask.
 * Models in `skip` are passed over (the ones that failed). Returns a draw part with `source` ('look' | 'game' | 'preset')
 * and `item`, or null when the game has none to give.
 */
export function gamePartFor(raw, draw, part, skip = new Set()) {
  if (!raw?.models || !part?.slot) return null;
  const slot = part.slot;
  const make = (key, morphs, source, item = null) => ({
    slot, kind: 'game', model: key, morphs: Object.fromEntries(morphs.map((n) => [n, 1])), gradient: part.gradient ?? null, tint: part.tint ?? 'body',
    ...(part.tint === 'item' && itemTints(item?.tints) ? { tints: itemTints(item.tints) } : {}), source, item: item?.name ?? null,
  });
  const fb = part.fallback;
  if (fb && raw.models[fb.key] && !skip.has(fb.key)) return make(fb.key, Array.isArray(fb.morphs) ? fb.morphs : [], 'look');
  const items = raw.items && typeof raw.items === 'object' ? raw.items : {};
  const mask = new Set(draw?.mask ?? (draw?.gender === 'female' ? ['Female'] : []));
  const preset = (Array.isArray(raw.presets) ? raw.presets : []).find((p) => p && draw?.preset && hex8(p.id) === draw.preset);
  const ids = [];
  if (slot === 'hair' || slot === 'beard') ids.push(['game', draw?.gameItems?.[slot]]);
  ids.push(['preset', hex8(preset?.parts?.[slot])]);
  for (const [source, id] of ids) {
    const it = id ? items[id] : null;
    if (!it) continue;
    const m = gameModelOf(raw, it, slot, mask);
    if (m.key && !skip.has(m.key)) return make(m.key, m.morphs, source, it);
  }
  return null;
}

/** Which colour's gradient a slot's materials sample (the beard's on the beard, else the hair's). */
export const gradientSlot = (slot) => (slot === 'beard' ? 'beard' : 'hair');
