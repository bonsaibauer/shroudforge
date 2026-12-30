// SPDX-License-Identifier: MIT
// The files of a mod's own model (a glTF), with no three.js and no DOM: which paths the view may read and how big they may
// be. Lane char3d-parts' resolver gives a mod part as {kind: 'gltf', url, attach}, its url relative to the editor art
// (kiln-manage gameart::modded_looks copies the mod's .glb/.gltf and every buffer and image it names into
// `modded/looks/<mod folder>/`, refusing anything that leaves the mod's folder). The view reads only inside that folder:
// a uri that names a scheme (`http:`, `file:`, `blob:`, a drive), a host (`//host`), an absolute path, a backslash, a
// control character or a `..` above the folder is refused, never fetched; `data:` uris are decoded here (they are part of
// the file, already bounded by its size), never handed to a loader that would fetch them.

/** Bounds of one mod model: its file, everything it names, the files it may name, its vertices, its textures' side. */
export const MOD_LIMITS = Object.freeze({ fileBytes: 64 << 20, totalBytes: 128 << 20, files: 256, vertices: 500_000, indices: 3_000_000, textureSide: 1024 });

/** The folder every mod model is copied to, under the editor art. */
export const MOD_ROOT = ['modded', 'looks'];

const BAD_CHAR = /[\u0000-\u001f\u007f\\:]/;  // control characters, a backslash, a scheme or drive colon

/** One path segment decoded, or null when it can't be part of a plain path (bad escapes, separators hidden in escapes). */
function segment(raw) {
  let s;
  try { s = decodeURIComponent(raw); } catch { return null; }
  return BAD_CHAR.test(s) || s.includes('/') ? null : s;
}

/** A plain relative path ("a/b.bin", percent escapes allowed) -> its decoded segments, or null. */
function plainSegments(path) {
  if (typeof path !== 'string' || !path || path.trim() !== path || path.startsWith('/') || BAD_CHAR.test(path)) return null;
  const out = [];
  for (const raw of path.split('/')) {
    const s = segment(raw);
    if (s == null) return null;
    out.push(s);
  }
  return out;
}

/** Decoded segments -> the url path the kiln-asset protocol serves them at (each segment escaped). */
export const urlPath = (segs) => segs.map((s) => encodeURIComponent(s)).join('/');

/**
 * A mod model's url (relative to the editor art, as lane char3d-parts gives it) -> {path: its segments, root: the mod's
 * folder (`modded/looks/<folder>`), dir: the folder the file sits in}, or null when it is not a plain path inside a mod's
 * folder of `modded/looks/`.
 */
export function modModelPath(url) {
  const segs = plainSegments(url);
  if (!segs || segs.length < 4 || segs[0] !== MOD_ROOT[0] || segs[1] !== MOD_ROOT[1]) return null;
  if (segs.some((s) => s === '' || s === '.' || s === '..')) return null;
  if (!/\.(glb|gltf)$/i.test(segs[segs.length - 1])) return null;
  return { path: segs, root: segs.slice(0, 3), dir: segs.slice(0, -1) };
}

/**
 * A uri inside a mod model (a buffer's or an image's) -> {data: bytes} for a `data:` uri, {path: segments} for a plain
 * relative path that stays inside the mod's folder, else null (refused: never fetched).
 */
export function modResource(model, uri) {
  if (typeof uri !== 'string') return null;
  if (/^data:/i.test(uri)) {
    const bytes = dataUriBytes(uri);
    return bytes ? { data: bytes } : null;
  }
  const segs = plainSegments(uri);
  if (!segs) return null;
  const out = [...model.dir];
  for (const s of segs) {
    if (s === '' || s === '.') continue;
    if (s === '..') { if (out.length <= model.root.length) return null; out.pop(); } else out.push(s);
  }
  if (out.length <= model.root.length || out.slice(0, model.root.length).some((s, i) => s !== model.root[i])) return null;
  return { path: out };
}

/** A `data:[type][;base64],payload` uri -> its bytes (base64 or percent-encoded), or null when it is not one. */
export function dataUriBytes(uri) {
  const m = /^data:([^,]*),(.*)$/is.exec(uri);
  if (!m) return null;
  try {
    if (/;base64$/i.test(m[1])) {
      const bin = atob(m[2].replace(/\s+/g, ''));
      const out = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
      return out;
    }
    return new TextEncoder().encode(decodeURIComponent(m[2]));
  } catch {
    return null;
  }
}

/** A glTF file's JSON: a .glb's JSON chunk or a .gltf's text. Throws on anything else. */
export function gltfJson(bytes) {
  const u8 = bytes instanceof Uint8Array ? bytes : new Uint8Array(bytes);
  const dv = new DataView(u8.buffer, u8.byteOffset, u8.byteLength);
  if (u8.length >= 20 && dv.getUint32(0, true) === 0x46546c67) {  // "glTF"
    const length = dv.getUint32(8, true), jsonLen = dv.getUint32(12, true), type = dv.getUint32(16, true);
    if (length > u8.length || type !== 0x4e4f534a || 20 + jsonLen > length) throw new Error('mod model: a broken .glb');
    return JSON.parse(new TextDecoder().decode(u8.subarray(20, 20 + jsonLen)));
  }
  return JSON.parse(new TextDecoder().decode(u8));
}

/** Every uri a glTF names that a loader would read: [{kind: 'buffer' | 'image', index, uri}]. */
export function gltfUris(json) {
  const out = [];
  (json?.buffers ?? []).forEach((b, index) => { if (b && b.uri !== undefined) out.push({ kind: 'buffer', index, uri: b.uri }); });
  (json?.images ?? []).forEach((b, index) => { if (b && b.uri !== undefined) out.push({ kind: 'image', index, uri: b.uri }); });
  return out;
}

/**
 * The joint of the character's skeleton a glTF node stands for, in the order Kiln's model cook tries them (tools/modelcook
 * cook/skin.py Target.joint_of over the game's skeleton, whose joints are named `j<index>`): the name `j<index>`, else the
 * joint index tools/kfc's export keeps in the node's extras (`keen_joint`), else a name starting `j<index>_` (`j17_Head`,
 * as `kiln skeleton player` writes them). null when it stands for none.
 */
export function jointOfNode(name, extras, jointCount) {
  const n = String(name ?? '');
  let j = /^j(0|[1-9]\d*)$/.test(n) ? Number(n.slice(1)) : null;
  if (j == null && extras?.keen_joint != null) j = extras.keen_joint;
  if (j == null) { const m = /^j(\d+)_/.exec(n); if (m) j = Number(m[1]); }
  return Number.isInteger(j) && j >= 0 && j < jointCount ? j : null;
}

/** The player skeleton's slots (its animation graph's slotBoneIndexMapping; docs/re/building.md, "Rigid attachment"):
 *  what a mod model's `attach` names, as the cook reads it (tools/modelcook cook/steps.py attach_joint). */
export const PLAYER_SLOTS = Object.freeze({ head: 17, chest: 15, pelvis: 1, footl: 5, footr: 9, handr: 94, handl: 64, handpalmr: 74, handpalml: 44, kneer: 7, kneel: 3, arml: 67, block: 66 });

/** An `attach` (a slot's name in any case, or `j<index>` / `J<index>`, as cook/steps.py attach_joint reads it) -> the
 *  joint, or null when the skeleton has no such joint. */
export function attachJoint(attach, jointCount) {
  if (attach == null || attach === '') return null;
  const s = String(attach);
  const m = /^[jJ](\d+)$/.exec(s);
  const j = m ? Number(m[1]) : Object.hasOwn(PLAYER_SLOTS, s.toLowerCase()) ? PLAYER_SLOTS[s.toLowerCase()] : null;
  return Number.isInteger(j) && j >= 0 && j < jointCount ? j : null;
}
