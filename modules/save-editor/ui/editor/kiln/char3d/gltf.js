// SPDX-License-Identifier: MIT
// A mod's own model (a glTF: a mod hairstyle, beard or body part, Kiln's WornLook.Model), for the character view. Its own
// chunk (three's GLTFLoader): loaded only when a look has a mod model. The files are read here, inside the mod's copied
// folder only (modfiles.js); the loader is handed them as blob: urls and can fetch nothing else.
//
// Bound to the character as Kiln's model cook binds it for the game (tools/modelcook cook/gltf.py and cook/skin.py), so the
// view draws what the game draws:
//  - a skinned mesh: its vertices into bind pose by its skin (world(joint) x inverse bind, the same for every joint that
//    has weight, else it is refused as the cook refuses it), then each glTF joint to the character's skeleton joint by
//    name (`j<index>`, `j<index>_<slot>`, extras.keen_joint), skinned with the creator's still pose like the game's parts;
//  - a mesh without a skin: its node transform, then every vertex on one joint: `attach` (a slot's name or j<index>, the
//    file's origin at that joint's bind position), else the nearest joint above the mesh in the file;
//  - morph targets by name (the BlendShapeFlags names, any case: Female, Hat, Hood, Jaw01..16 ...), position deltas only;
//  - meshes named reference_* (the body `kiln skeleton player` puts in to model around) are left out;
//  - bones of the mod's own (a look's `bones`) are drawn at rest: each hangs on the nearest bone of the character above it,
//    and a rigid model's `attach` may name one (found in the bone set's model, `rig`, else in the model's file).
// Its material is the glTF's own unless the look maps its material name (or "*") to a game material in the character art
// (CharacterView.js buildModPart, so mod body parts tint with the character's skin/eyebrows/eyes); its textures are
// scaled down to the art's 1024 cap. Bounded: file sizes, file count, vertices and indices (modfiles.js MOD_LIMITS).
import * as THREE from 'three';
import { GLTFLoader } from 'three/addons/loaders/GLTFLoader.js';
import { BLEND_FLAGS } from './format.js';
import { invertAffine } from './maths.js';
import { attachJoint, gltfJson, gltfUris, jointOfNode, MOD_LIMITS, modModelPath, modResource, urlPath } from './modfiles.js';

/** The bind poses of a skin's weighted joints may differ by this much (a matrix element), as the cook allows. */
const BIND_TOLERANCE = 2e-3;
const FLAG = new Map(BLEND_FLAGS.map((f) => [f.toLowerCase(), f]));
/** What the loader gets for a url it was not given: a blob that does not exist (no fetch leaves the page). */
const REFUSED = 'blob:kiln-refused';
const TEXTURE_SLOTS = ['map', 'normalMap', 'roughnessMap', 'metalnessMap', 'aoMap', 'emissiveMap', 'alphaMap', 'bumpMap', 'clearcoatMap',
  'clearcoatNormalMap', 'clearcoatRoughnessMap', 'sheenColorMap', 'sheenRoughnessMap', 'specularIntensityMap', 'specularColorMap',
  'transmissionMap', 'thicknessMap', 'iridescenceMap', 'iridescenceThicknessMap', 'anisotropyMap', 'lightMap', 'displacementMap'];

/**
 * Loads a mod model for the view: {pieces: [{name, materialName, geometry, material}], bytes, dispose()}: geometries with `skinIndex`
 * on the character's skeleton joints, morph targets named by their flag. Throws (the part falls back) when it can't be
 * drawn as the game would draw it, or when it names a file outside its folder.
 *   url       the part's model url, relative to the editor art (`modded/looks/<mod>/...`)
 *   attach    its `attach` (a rigid model on one joint) or null
 *   bones     the model is weighted to bones of the mod's own
 *   rig       the url of the bone set's model, or null
 *   read(path, maxBytes) -> Promise<ArrayBuffer>: a file under the editor art (the path's segments url-escaped)
 *   skeleton  the character's skeleton from the art (FORMAT.md `skeletons[id]`: jointCount, inverseBind)
 */
export async function loadModModel({ url, attach = null, bones = false, rig = null, read, skeleton, limits = MOD_LIMITS }) {
  const where = modModelPath(url);
  if (!where) throw new Error(`mod model ${url}: not a model file of a mod's looks folder`);
  const jointCount = Number(skeleton?.jointCount ?? skeleton?.inverseBind?.length) || 0;
  if (!jointCount) throw new Error(`mod model ${url}: the character art has no skeleton to put it on`);
  const take = (bytes, what) => {
    if (bytes.byteLength > limits.fileBytes) throw new Error(`mod model ${url}: ${what} is ${bytes.byteLength} bytes (at most ${limits.fileBytes})`);
    return bytes;
  };
  const main = new Uint8Array(take(await read(urlPath(where.path), limits.fileBytes), 'the file'));
  let total = main.byteLength;
  const uris = gltfUris(gltfJson(main));
  if (uris.length > limits.files) throw new Error(`mod model ${url}: names ${uris.length} files (at most ${limits.files})`);
  const blobs = new Map();
  try {
    for (const u of uris) {
      if (blobs.has(u.uri)) continue;
      const r = modResource(where, u.uri);
      if (!r) throw new Error(`mod model ${url}: ${u.kind} ${u.index} names ${JSON.stringify(String(u.uri).slice(0, 120))}, not a file of its folder: refused`);
      const bytes = r.data ?? new Uint8Array(take(await read(urlPath(r.path), limits.fileBytes), r.path.join('/')));
      total += bytes.byteLength;
      if (total > limits.totalBytes) throw new Error(`mod model ${url}: its files are more than ${limits.totalBytes} bytes`);
      blobs.set(u.uri, URL.createObjectURL(new Blob([bytes])));
    }
    // a rigid model on a bone of the mod's own: where the bone set's file has that bone at rest, as the cook takes it, else
    // the model's own file
    let own = null;
    if (bones && attach != null && attach !== '' && attachJoint(attach, jointCount) == null) {
      const set = modModelPath(rig);
      if (set) own = restNode(gltfJson(new Uint8Array(take(await read(urlPath(set.path), limits.fileBytes), set.path.join('/')))), String(attach), jointCount);
      own ??= restNode(gltfJson(main), String(attach), jointCount);
    }
    const manager = new THREE.LoadingManager();
    manager.setURLModifier((u) => blobs.get(u) ?? REFUSED);
    const gltf = await new GLTFLoader(manager).parseAsync(main.buffer.slice(main.byteOffset, main.byteOffset + main.byteLength), '');
    try {
      return { ...bind(gltf, { url, attach, bones, own, skeleton, jointCount, limits }), bytes: total };
    } finally {
      freeSource(gltf);
    }
  } finally {
    for (const b of blobs.values()) URL.revokeObjectURL(b);
  }
}

/** Where the node named `name` of a glTF's JSON is at rest (its world position) and the nearest joint of the character's
 *  skeleton on it or above it; null when the file has no such node, or none with a joint. */
function restNode(doc, name, jointCount) {
  const nodes = Array.isArray(doc?.nodes) ? doc.nodes : [];
  const parent = new Map();
  nodes.forEach((n, i) => { for (const c of n?.children ?? []) parent.set(c, i); });
  const world = new THREE.Matrix4();
  let joint = null;
  const seen = new Set();
  for (let i = nodes.findIndex((n) => n?.name === name); i >= 0 && !seen.has(i); i = parent.get(i) ?? -1) {
    seen.add(i);
    const n = nodes[i] ?? {};
    const local = new THREE.Matrix4();
    if (Array.isArray(n.matrix) && n.matrix.length === 16) local.fromArray(n.matrix);
    else local.compose(new THREE.Vector3().fromArray(n.translation ?? [0, 0, 0]), new THREE.Quaternion().fromArray(n.rotation ?? [0, 0, 0, 1]),
      new THREE.Vector3().fromArray(n.scale ?? [1, 1, 1]));
    world.premultiply(local);
    joint ??= jointOfNode(n.name, n.extras, jointCount);
  }
  return joint == null ? null : { joint, position: [world.elements[12], world.elements[13], world.elements[14]] };
}

/** The loader's own objects: geometries (never uploaded) and whatever bind() did not keep. */
function freeSource(gltf) {
  gltf.scene.traverse((o) => { if (o.isMesh) o.geometry.dispose(); });
}

/** A joint's bind pose (the inverse of its inverse bind) in the view's space, or null when the art has none. */
function bindMatrix(skeleton, j) {
  const ib = skeleton.inverseBind?.[j];
  if (!ib) return null;
  return new THREE.Matrix4().fromArray(invertAffine(ib.length === 12 ? [ib[0], ib[1], ib[2], 0, ib[3], ib[4], ib[5], 0, ib[6], ib[7], ib[8], 0, ib[9], ib[10], ib[11], 1] : ib));
}
/** Where a joint sits in bind pose. */
function bindPosition(skeleton, j) {
  const m = bindMatrix(skeleton, j);
  return m ? [m.elements[12], m.elements[13], m.elements[14]] : [0, 0, 0];
}

function differ(a, b) {
  let d = 0;
  for (let i = 0; i < 16; i++) d = Math.max(d, Math.abs(a.elements[i] - b.elements[i]));
  return d;
}

/** The meshes of a loaded glTF, bound to the character's skeleton (see the file's header). */
function bind(gltf, { url, attach, bones, own, skeleton, jointCount, limits }) {
  gltf.scene.updateMatrixWorld(true);
  const meshes = [];
  const leftOut = (o) => { for (let p = o; p; p = p.parent) if (/^reference_/i.test(p.name ?? '')) return true; return false; };
  gltf.scene.traverse((o) => { if (o.isMesh && !leftOut(o)) meshes.push(o); });
  if (!meshes.length) throw new Error(`mod model ${url}: no mesh in it`);
  const rigid = attach != null && attach !== '' ? attachJoint(attach, jointCount) ?? own?.joint ?? null : null;
  if (attach != null && attach !== '' && rigid == null) throw new Error(`mod model ${url}: attach ${JSON.stringify(attach)} is not a joint of the character's skeleton`);
  let vertices = 0, indices = 0;
  const pieces = [], textures = new Set(), materials = new Set();
  try {
    for (const m of meshes) {
      const src = m.geometry;
      const pos = src.getAttribute('position');
      if (!pos) continue;
      const n = pos.count;
      vertices += n; indices += src.index ? src.index.count : n;
      if (vertices > limits.vertices || indices > limits.indices) throw new Error(`mod model ${url}: more than ${limits.vertices} vertices or ${limits.indices} indices`);
      const geo = new THREE.BufferGeometry();
      for (const name of ['position', 'normal', 'tangent', 'uv', 'color']) {
        const a = src.getAttribute(name);
        if (a) geo.setAttribute(name, cloneAttribute(a));
      }
      geo.setIndex(src.index ? new THREE.BufferAttribute(Uint32Array.from(src.index.array), 1) : new THREE.BufferAttribute(Uint32Array.from({ length: n }, (_, i) => i), 1));
      // morph targets: position deltas only (as the cook keeps them), named by their flag in the game's spelling
      const morphs = src.morphAttributes.position ?? [];
      if (morphs.length) {
        const names = new Map(Object.entries(m.morphTargetDictionary ?? {}).map(([k, i]) => [i, k]));
        geo.morphAttributes.position = morphs.map((a, i) => {
          const c = cloneAttribute(a, src.morphTargetsRelative ? null : pos);
          const raw = names.get(i) ?? String(i);
          c.name = FLAG.get(raw.toLowerCase()) ?? raw;
          return c;
        });
        geo.morphTargetsRelative = true;
      }
      const joints = new Uint16Array(n * 4), weights = new Float32Array(n * 4);
      let toBind;
      if (m.isSkinnedMesh) {
        if (rigid != null) throw new Error(`mod model ${url}: mesh ${m.name || '?'} is weighted, so its skin moves it: a model with "attach" has none`);
        const sk = m.skeleton, si = src.getAttribute('skinIndex'), sw = src.getAttribute('skinWeight');
        if (!si || !sw) throw new Error(`mod model ${url}: mesh ${m.name || '?'} has a skin but no weights`);
        const to = sk.bones.map((b) => jointOfNode(b.name, b.userData, jointCount));
        // bones of the mod's own are drawn at rest: each hangs on the nearest bone of the character above it
        const hung = [];
        if (bones) {
          sk.bones.forEach((b, s) => {
            for (let p = b.parent; p && to[s] == null; p = p.parent) {
              to[s] = jointOfNode(p.name, p.userData, jointCount);
              if (to[s] != null) hung[s] = p;
            }
          });
        }
        // the file's rest pose has to be the skeleton's bind pose (the cook's _check_rest): a weighted joint elsewhere
        // would move every vertex by the difference in the game, so the cook refuses the model, and so does the view
        const atRest = new Set();
        const checkRest = (s) => {
          if (atRest.has(s)) return;
          const want = bindMatrix(skeleton, to[s]);
          const node = hung[s] ?? sk.bones[s];
          if (want && differ(node.matrixWorld, want) > BIND_TOLERANCE) throw new Error(`mod model ${url}: joint ${node.name} is not where the character's skeleton has it (the mesh is bound to another pose)`);
          atRest.add(s);
        };
        let first = null;
        for (let v = 0; v < n; v++) {
          let sum = 0;
          for (let k = 0; k < 4; k++) {
            const w = sw.getComponent(v, k);
            if (!(w > 0)) continue;
            const s = si.getComponent(v, k);
            if (to[s] == null) throw new Error(`mod model ${url}: joint ${sk.bones[s]?.name ?? s} has weights and is not a joint of the character's skeleton`);
            checkRest(s);
            const at = new THREE.Matrix4().multiplyMatrices(sk.bones[s].matrixWorld, sk.boneInverses[s]);
            if (!first) first = at;
            else if (differ(at, first) > BIND_TOLERANCE) throw new Error(`mod model ${url}: its joints don't agree on the bind pose (the armature is not at its rest pose in the file)`);
            joints[v * 4 + k] = to[s]; weights[v * 4 + k] = w; sum += w;
          }
          if (!(sum > 0)) throw new Error(`mod model ${url}: vertex ${v} of mesh ${m.name || '?'} has no weight`);
          for (let k = 0; k < 4; k++) weights[v * 4 + k] /= sum;
        }
        toBind = first ?? new THREE.Matrix4();
      } else {
        let j = rigid;
        if (j == null) {
          for (let p = m; p && j == null; p = p.parent) {
            j = jointOfNode(p.name, p.userData, jointCount);
            // the joint node it hangs from has to be at the skeleton's bind pose too (the cook's _check_rest)
            const want = j == null ? null : bindMatrix(skeleton, j);
            if (want && differ(p.matrixWorld, want) > BIND_TOLERANCE) throw new Error(`mod model ${url}: joint ${p.name} is not where the character's skeleton has it (the mesh is bound to another pose)`);
          }
        }
        if (j == null) throw new Error(`mod model ${url}: mesh ${m.name || '?'} has no skin and no joint above it, and the model names no "attach"`);
        toBind = m.matrixWorld.clone();
        if (rigid != null) {
          const b = attachJoint(attach, jointCount) == null ? own.position : bindPosition(skeleton, j);
          toBind.premultiply(new THREE.Matrix4().makeTranslation(b[0], b[1], b[2]));
        }
        for (let v = 0; v < n; v++) { joints[v * 4] = j; weights[v * 4] = 1; }
      }
      geo.applyMatrix4(toBind);
      const lin = new THREE.Matrix3().setFromMatrix4(toBind);
      for (const a of geo.morphAttributes.position ?? []) a.applyMatrix3(lin);
      if (toBind.determinant() < 0) {  // a mirrored node: the triangles keep facing out
        const ix = geo.index.array;
        for (let t = 0; t + 2 < ix.length; t += 3) { const x = ix[t + 1]; ix[t + 1] = ix[t + 2]; ix[t + 2] = x; }
      }
      geo.setAttribute('skinIndex', new THREE.Uint16BufferAttribute(joints, 4));
      geo.setAttribute('skinWeight', new THREE.BufferAttribute(weights, 4));
      const material = Array.isArray(m.material) ? m.material[0] : m.material;
      materials.add(material);
      for (const k of TEXTURE_SLOTS) if (material?.[k]?.isTexture) textures.add(material[k]);
      pieces.push({ name: m.name || `mesh${pieces.length}`, materialName: material?.name ?? '', geometry: geo, material });
    }
    if (!pieces.length) throw new Error(`mod model ${url}: no mesh with positions in it`);
    for (const t of textures) capTexture(t, limits.textureSide);
  } catch (e) {
    for (const p of pieces) p.geometry.dispose();
    const all = new Set(), allTex = new Set();
    gltf.scene.traverse((o) => {
      for (const x of o.isMesh ? (Array.isArray(o.material) ? o.material : [o.material]) : []) {
        if (!x) continue;
        all.add(x);
        for (const k of TEXTURE_SLOTS) if (x[k]?.isTexture) allTex.add(x[k]);
      }
    });
    freeMaterials(all, allTex);
    throw e;
  }
  // what the file has and the view does not draw (reference_* bodies, a mesh's other materials): freed now
  const unused = new Set(), unusedTex = new Set();
  gltf.scene.traverse((o) => {
    if (!o.isMesh) return;
    for (const x of Array.isArray(o.material) ? o.material : [o.material]) {
      if (!x || materials.has(x)) continue;
      unused.add(x);
      for (const k of TEXTURE_SLOTS) if (x[k]?.isTexture && !textures.has(x[k])) unusedTex.add(x[k]);
    }
  });
  freeMaterials(unused, unusedTex);
  return {
    pieces,
    dispose() {
      for (const p of pieces) p.geometry.dispose();
      freeMaterials(materials, textures);
    },
  };
}

function freeMaterials(materials, textures) {
  for (const t of textures) { t.dispose(); t.image?.close?.(); }
  for (const m of materials) m?.dispose();
}

/** A plain copy of an attribute (interleaved or not); with `base`, absolute morph positions become deltas. */
function cloneAttribute(a, base = null) {
  const out = new Float32Array(a.count * a.itemSize);
  for (let i = 0; i < a.count; i++) for (let k = 0; k < a.itemSize; k++) out[i * a.itemSize + k] = a.getComponent(i, k) - (base ? base.getComponent(i, k) : 0);
  return new THREE.BufferAttribute(out, a.itemSize, false);
}

/** A texture's picture made no larger than `side` (the art's own cap): a mod's 4096 texture costs what the game's do. */
function capTexture(t, side) {
  const img = t.image, w = img?.width ?? 0, h = img?.height ?? 0;
  if (!(w > side || h > side)) return;
  const k = side / Math.max(w, h), cw = Math.max(1, Math.round(w * k)), ch = Math.max(1, Math.round(h * k));
  const c = typeof OffscreenCanvas === 'function' ? new OffscreenCanvas(cw, ch) : Object.assign(document.createElement('canvas'), { width: cw, height: ch });
  c.getContext('2d').drawImage(img, 0, 0, cw, ch);
  img.close?.();
  t.image = c;
  t.needsUpdate = true;
}
