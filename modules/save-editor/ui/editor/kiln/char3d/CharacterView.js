// SPDX-License-Identifier: MIT
// CharacterView: the look editor's 3D character (route A of dev33/out/char-preview-study/REPORT.md), a renderer for
// LookViewport.jsx's interface (registerLookRenderer; this file's `mountCharacterView` is what index.js's mount loads).
// It draws the game's own meshes, textures and colours from the player's character art (Game art kind `character`) with
// the game's material rules (material.js), in the creator's still pose, from the creator's cameras, on the creator's
// stage (stage.js). Performance floor: a frame is drawn only when something changed (a pick, a turn, a resize, a camera
// glide); nothing runs while idle or hidden; every GPU object is freed on dispose.
//
// mountCharacterView(host, scene, ctx, options) -> {update(scene), resize(w, h, dpr), active(on), dispose(), debug}
//   options.art      {index(): object | Promise<object>, bytes(path, base?): Promise<ArrayBuffer>}: the art (index.js
//                    artSource); `base` is the look's files prefix (scene.model.urls.art) when it gives one
//   options.resolve  (scene, art, index) -> a look to draw (format.js normaliseDraw reads it) | undefined | a Promise;
//                    default: scene.model (lane char3d-parts; null while scene.modelState is 'loading': the stand-in
//                    stays; 'none': no art, ctx.fail), else scene.draw, else the spike's own look (its scene.json)
//   options.look     overrides of stage.js LOOK; options.tintPacking 'linear' | 'srgb' | 'decode' (maths.js tintBytes)
//   options.debug    null | 'albedo' | 'normal' | 'vnormal' | 'nmap' | 'tint' | 'params' | 'uv' | 'alpha' (material.js DEBUG_MODES)
//   options.textures 'auto' (BCn as KTX2 where the GPU takes it) | 'fallback' (debug: always the 8-bit pictures, as a GPU
//                    without the BC extensions; index.js sets it in dev builds from localStorage `kiln.char3d.textures`)
//   options.editorBase the editor art's address, which mod models' urls are relative to (scene.model.urls.editor wins)
//   options.lostWaitMs (3000): how long a lost WebGL context may take to come back before the stand-in takes over
//   options.idleTextureBytes (32 MB): the texture memory kept for looks no longer drawn (idle materials' textures, then
//                    idle textures: each pool up to this), so going back to a look is quick and memory stays bounded
//   options.centre   false keeps the creator's lookAt x/z (its character left of centre on a 16:9 screen)
//   options.maxPixelRatio (2), options.maxPixels (2.4 M): the drawing buffer's cap (the Deck's APU)
//   options.software true (the launcher knows its GL is software) | 'probe' (find out: glprobe.js) | false (default): on a
//                    software GL the 8-bit pictures are used (llvmpipe decodes every BC texel: ~3 s to the first frame with
//                    KTX2, ~0.4 s with the pictures) and the pixel ratio is 1
// A failure the view hands to ctx.fail carries `code` (preview-state.js FAIL_LINES: what the stand-in then says):
// 'no-webgl', 'context-lost', 'no-art', 'undrawable', 'load'. ctx.waiting() (when the host has it) puts the stand-in back
// while a lost context may still come back; the next ctx.ready() takes it away again. ctx.report(reports) (when the host
// has it) gets the parts drawn as the game's instead (debug.stats().reports) after each look.
import * as THREE from 'three';
import { drawnHeight } from '../look-parts.js';
import { drawOfSpike, gamePartFor, jointCountOf, materialDesc, normaliseArt, normaliseDraw, parseGeometry, parseGroup, parseIndex, partsToDraw, poseOf, textureSource } from './format.js';
import { clampZoom, creatorCamera, mixCamera, skinMatrices, tintBytes, VIEW_NAMES } from './maths.js';
import { createMaterial, DEBUG_MODES, disposeMaterial, passesOf, sharedUniforms } from './material.js';
import { buildStage, LOOK } from './stage.js';
import { compressedTexture, disposeTexture, gpuTakes, gradientTexture, imageTexture, parseKtx2, pickSource, probeGpu, textureBytes, whiteTexture } from './textures.js';
import { softwareGl } from './glprobe.js';

/** An error the stand-in explains (preview-state.js failLine): `code` says which. */
export function cantDraw(code, message) {
  const e = new Error(message);
  e.code = code;
  return e;
}

// a front camera for art without the creator's views (the synthetic fixtures): generic numbers, not the game's
const PLAIN_VIEWS = {
  fullBody: { lookAt: { x: 0, y: 0.9, z: 0 }, distance: 4.4, pitch: 0, yaw: 180, fov: 30 },
  head: { lookAt: { x: 0, y: 1.6, z: 0 }, distance: 2.4, pitch: 0, yaw: 180, fov: 14 },
  eyeColorView: { lookAt: { x: 0, y: 1.65, z: 0 }, distance: 1.4, pitch: 0, yaw: 180, fov: 12 },
};

let tick = 0;
/** Reference-counted GPU resources with a short idle list (a player flicking between two hairstyles reloads nothing): at
 *  most `keep` idle entries, and with `cost`, at most `budget` bytes of them (the oldest go first). */
class Pool {
  constructor(free, keep, { cost = null, budget = Infinity } = {}) { this.m = new Map(); this.free = free; this.keep = keep; this.cost = cost; this.budget = budget; }
  get(key, make) {
    let e = this.m.get(key);
    if (!e) {
      e = { v: null, done: null, refs: 0, t: 0 };
      e.v = Promise.resolve().then(make).then((v) => { e.done = v; return v; }, (err) => { if (this.m.get(key) === e) this.m.delete(key); throw err; });
      this.m.set(key, e);
    }
    e.refs++; e.t = ++tick;
    return e.v;
  }
  release(key) { const e = this.m.get(key); if (e) { e.refs = Math.max(0, e.refs - 1); e.t = ++tick; } }
  trim() {
    const idle = [...this.m].filter(([, e]) => e.refs === 0).sort((a, b) => a[1].t - b[1].t);
    const cost = (e) => (this.cost && e.done ? this.cost(e.done) : 0);
    let n = idle.length, bytes = idle.reduce((a, [, e]) => a + cost(e), 0);
    for (const [k, e] of idle) {
      if (n <= this.keep && bytes <= this.budget) break;
      n--; bytes -= cost(e);
      this.drop(k, e);
    }
  }
  /** What an entry holds, once made (null before). */
  peek(key) { return this.m.get(key)?.done ?? null; }
  drop(k, e) { this.m.delete(k); if (e.done) this.free(e.done); else e.v.then(this.free, () => {}); }
  clear() { for (const [k, e] of [...this.m]) this.drop(k, e); }
  get size() { return this.m.size; }
}

const lin = (c) => (Array.isArray(c) ? c : c?.linear ?? null);
const WAIT = Symbol('wait');  // the look isn't resolved yet (its art loads): keep the stand-in, no failure
const sameJson = (a, b) => JSON.stringify(a ?? null) === JSON.stringify(b ?? null);
const reducedMotionNow = () => typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

/** A BufferGeometry from parsed streams (format.js parseGeometry). */
export function toBufferGeometry(g) {
  const geo = new THREE.BufferGeometry();
  geo.setAttribute('position', new THREE.BufferAttribute(g.position instanceof Float32Array ? g.position : Float32Array.from(g.position), 3));
  if (g.normal) geo.setAttribute('normal', new THREE.BufferAttribute(Float32Array.from(g.normal), 3));
  if (g.tangent) geo.setAttribute('tangent', new THREE.BufferAttribute(Float32Array.from(g.tangent), 4));
  if (g.uv) geo.setAttribute('uv', new THREE.BufferAttribute(g.uv instanceof Float32Array ? g.uv : Float32Array.from(g.uv), 2));
  if (g.color) geo.setAttribute('color', new THREE.BufferAttribute(g.color instanceof Float32Array ? g.color : Float32Array.from(g.color), 4));
  if (g.joints && g.weights) {
    geo.setAttribute('skinIndex', new THREE.Uint16BufferAttribute(g.joints instanceof Uint16Array ? g.joints : Uint16Array.from(g.joints), 4));
    geo.setAttribute('skinWeight', new THREE.BufferAttribute(g.weights instanceof Float32Array ? g.weights : Float32Array.from(g.weights), 4));
  }
  if (g.index) geo.setIndex(new THREE.BufferAttribute(g.index instanceof Uint32Array || g.index instanceof Uint16Array ? g.index : Uint32Array.from(g.index), 1));
  const names = Object.keys(g.morphs ?? {});
  if (names.length) {
    geo.morphAttributes.position = names.map((n) => { const a = new THREE.BufferAttribute(g.morphs[n], 3); a.name = n; return a; });
    geo.morphTargetsRelative = true;
  }
  return geo;
}

/** A submesh of a vertex group: the group's attributes (one upload, shared) and the submesh's own index. */
function submeshGeometry(group, index) {
  const geo = new THREE.BufferGeometry();
  for (const [name, a] of Object.entries(group.attributes)) geo.setAttribute(name, a);
  if (group.morphAttributes.position) { geo.morphAttributes.position = group.morphAttributes.position; geo.morphTargetsRelative = true; }
  geo.setIndex(new THREE.BufferAttribute(index, 1));
  return geo;
}

export function mountCharacterView(host, scene0, ctx, options = {}) {
  if (typeof WebGL2RenderingContext === 'undefined') throw cantDraw('no-webgl', "can't draw here: this window has no WebGL2");
  const look = { ...LOOK, ...(options.look ?? {}) };
  const art = options.art;
  if (!art?.index || !art?.bytes) throw cantDraw('no-art', 'character view: no character art source');
  const canvas = document.createElement('canvas');
  canvas.className = 'ke-c3d';
  canvas.style.cssText = 'display:block;width:100%;height:100%';
  canvas.dataset.frames = '0';
  const gl = canvas.getContext('webgl2', { antialias: options.antialias ?? true, alpha: false, depth: true, stencil: false, powerPreference: 'low-power', preserveDrawingBuffer: false });
  if (!gl) throw cantDraw('no-webgl', "can't draw here: WebGL2 is off or blocked in this window");
  const probed = probeGpu(gl);
  // a software GL (known, or found by timing): the 8-bit pictures and pixel ratio 1, as on a GPU without BC
  const soft = options.software === true ? { software: true, why: 'launcher' }
    : options.software === 'probe' ? softwareGl(gl, probed) : null;
  const noBc = (forced) => ({ ...probed, bc: Object.fromEntries(Object.keys(probed.bc).map((k) => [k, false])), forced, probed: probed.bc });
  // the debug switch: a GPU without the BC extensions (the 8-bit pictures everywhere), its real probe kept beside
  const timing = soft?.bcMs == null ? null : { bc: soft.bcMs, rgba: soft.rgbaMs };  // the probe's measure, GPU or not
  const gpu = options.textures === 'fallback' ? noBc('fallback')
    : soft?.software ? { ...noBc('software'), software: true, softwareWhy: soft.why, timing } : timing ? { ...probed, timing } : probed;
  let renderer = null, stage = null;
  try {
    renderer = new THREE.WebGLRenderer({ canvas, context: gl, powerPreference: 'low-power' });
    renderer.setClearColor(0x000000, 1);
    renderer.info.autoReset = true;
    const scene3 = new THREE.Scene();
    stage = buildStage(renderer, scene3, look);
    return makeView({ host, canvas, gl, gpu, renderer, scene3, stage, ctx, options, look, art, scene0 });
  } catch (e) {
    try { stage?.dispose(); renderer?.dispose(); renderer?.forceContextLoss(); } catch { /* freeing what we made */ }
    canvas.remove();
    throw e;
  }
}

function makeView({ host, canvas, gpu, renderer, scene3, stage: stage0, ctx, options, look, art }) {
  let stage = stage0;
  const camera = new THREE.PerspectiveCamera(30, 1, 0.05, 60);
  const turn = new THREE.Group(); turn.name = 'turn';
  const body = new THREE.Group(); body.name = 'body';
  turn.add(body); scene3.add(turn);
  const U = sharedUniforms();
  U.kDebug.value = DEBUG_MODES[options.debug] ?? 0;
  const white = whiteTexture();
  const reduced = ctx.reducedMotion ?? reducedMotionNow();
  const s = {
    active: true, dirty: true, raf: 0, frames: 0, disposed: false, ready: false, readyPending: false,
    width: 0, height: 0, view: null, yaw: 0, zoom: 1, shape: null, cam: null, tween: null,
    gen: 0, artRaw: null, artGen: 0, art: null, draw: null, parts: new Map(), grads: { hair: null, beard: null }, skeletonId: null,
    scene: null, reports: [], lost: false, lostTimer: 0, restored: 0, drawing: null,
    stats: { bc: 0, image: 0, fallbacks: 0, missing: 0, builds: 0 },
  };
  let skeleton = null, bones = [];
  const maxAniso = renderer.capabilities.getMaxAnisotropy();
  host.appendChild(canvas);

  // ---- resources ----
  const files = new Map();  // path -> Promise<ArrayBuffer>, only while models of one draw build
  const bytes = (path) => {
    if (!files.has(path)) files.set(path, Promise.resolve(art.bytes(path, s.draw?.base ?? undefined)));
    return files.get(path);
  };
  // idle textures are kept for a look the player goes back to, within a budget in bytes: the textures idle materials hold
  // (each material counts all of its own), then the idle textures themselves (25 creator presets in a row held 150-230 MB
  // by entry counts alone)
  const idleBytes = Number.isFinite(options.idleTextureBytes) ? Math.max(0, options.idleTextureBytes) : 32 << 20;
  const texPool = new Pool(disposeTexture, 24, { cost: textureBytes, budget: idleBytes });
  // a model's geometries (one per submesh), freed together: submeshes of one vertex group share its attributes
  const geoPool = new Pool((gs) => { for (const g of gs) g.dispose(); }, 24);
  const matPool = new Pool(disposeMaterial, 32, {
    cost: (mat) => (mat.userData.kilnTextures ?? []).reduce((a, [, key]) => a + textureBytes(texPool.peek(key)), 0), budget: idleBytes,
  });
  // mod models (their glTF: geometries, materials and textures together), loaded by gltf.js's own chunk
  const modPool = new Pool((m) => m.dispose(), 4);
  const editorBase = options.editorBase ?? art.editor ?? null;

  async function loadTexture(ref, srgb, clampEdge = false) {
    const src = textureSource(ref, s.art);
    const pick = pickSource(src, gpu);
    if (!pick) throw new Error(`character art: texture ${JSON.stringify(ref)} has no file`);
    const opts = { srgb: src.srgb ?? srgb, clampEdge, maxAnisotropy: maxAniso };
    if (pick.kind === 'bc') {
      try {
        const buf = await bytes(pick.path);
        const k = parseKtx2(buf);
        if (!gpuTakes(gpu, k.vkFormat)) throw new Error(`this GPU can't sample ${k.format.name}`);
        const t = compressedTexture(buf, opts);
        s.stats.bc++;
        return t;
      } catch (e) {
        if (!pick.fallback) throw e;
        s.stats.fallbacks++;
        const t = await imageTexture(await bytes(pick.fallback), opts);
        s.stats.image++;
        return t;
      }
    }
    const t = await imageTexture(await bytes(pick.path), opts);
    s.stats.image++;
    return t;
  }
  // keys carry the art's generation: a new extraction never reuses a file of the old one
  const texKey = (ref, srgb, clampEdge) => `${s.artGen}:${typeof ref === 'string' ? ref : JSON.stringify(ref)}|${srgb ? 's' : 'l'}${clampEdge ? 'c' : ''}`;
  const texture = (ref, srgb, clampEdge) => texPool.get(texKey(ref, srgb, clampEdge), () => loadTexture(ref, srgb, clampEdge));

  /** A submesh's material record: the index's (by id, with the submesh's render flags) or the spike's inline one. */
  const materialOf = (sm) => materialDesc(typeof sm.material === 'string' ? s.art.materials[sm.material] : sm.material, sm.flags ?? null);
  const MAP_ROLES = ['albedo', 'normal', 'params', 'tint0', 'tint1', 'tint2'];
  /** A material without the character's tint layers (its mask maps are not even loaded). */
  const untinted = (desc) => {
    const { tint0, tint1, tint2, ...maps } = desc.maps ?? {};
    return { ...desc, tintBits: 0, maps };
  };

  /** A material and the textures it holds for as long as it lives (released when the pool frees it). */
  async function makeMaterial(desc, pass, slot, hasColor, tints = null) {
    const maps = {}, held = [];
    try {
      await Promise.all(MAP_ROLES.filter((r) => desc.maps?.[r]).map(async (role) => {
        const srgb = role === 'albedo';
        const key = texKey(desc.maps[role], srgb, false);
        try {
          maps[role] = await texture(desc.maps[role], srgb, false);
          held.push(['tex', key]);
        } catch (e) {
          // a texture this GPU can't take and has no picture for, or a missing file: drawn without that map
          texPool.release(key);
          s.stats.missing++;
          console.warn(`Character view: ${desc.name ?? 'a material'} is drawn without its ${role} map.`, e);
        }
      }));
      const mat = createMaterial(desc, { maps, shared: U, slot, pass, look, white, hasColor, tints });
      mat.userData.kilnTextures = held;
      const lacking = MAP_ROLES.filter((r) => desc.maps?.[r] && !maps[r]);
      if (lacking.length) mat.userData.kilnLacking = lacking;
      return mat;
    } catch (e) {
      release(held);
      throw e;
    }
  }

  /** A model's geometries, one per submesh: FORMAT.md's file of vertex groups, or the spike's file per submesh. */
  async function modelGeometries(model, jointCount) {
    if (model.file) {
      const buf = await bytes(model.file);
      if (model.bytes != null && buf.byteLength !== model.bytes) throw new Error(`character art: ${model.file} has ${buf.byteLength} bytes, the index says ${model.bytes}`);
      const groups = (model.groups ?? []).map((g) => ({ g, made: null }));
      const geos = [];
      try {
        for (const sm of model.submeshes ?? []) {
          const grp = groups[sm.group];
          if (!grp) throw new Error(`character art: ${model.file}: a submesh names vertex group ${sm.group} of ${groups.length}`);
          if (!grp.made) { const g = parseGroup(buf, grp.g, { jointCount }); grp.made = toBufferGeometry(g); grp.count = g.vertexCount; }
          geos.push(submeshGeometry(grp.made, parseIndex(buf, sm.index, grp.count)));
        }
      } catch (e) {
        for (const g of geos) g.dispose();
        throw e;
      }
      return geos;
    }
    return Promise.all((model.submeshes ?? []).map(async (sm) => toBufferGeometry(parseGeometry(await bytes(sm.bin ?? sm.file), sm.streams, { jointCount }))));
  }

  /** Builds one part's meshes; returns {meshes, held: [[pool, key]]} (the caller releases `held` when the part goes). */
  async function buildPart(part, jointCount) {
    const model = s.art.models[part.model];
    const held = [];
    const meshes = [];
    try {
      const gk = `${s.artGen}:${part.model}`;
      held.push(['geo', gk]);
      const geos = await geoPool.get(gk, () => modelGeometries(model, jointCount));
      // a model of another skeleton than the pose's (none today: every VC_ model is the player's) is drawn unposed
      const ownSkeleton = !model.skeleton || !s.skeletonId || model.skeleton === s.skeletonId;
      const gslot = part.gradient === 'beard' ? 'beard' : 'hair';
      const item = part.tint === 'item';
      const tints = item ? part.tints ?? null : null;
      const who = item ? (tints ? `item:${tints.flat().join(',')}` : 'item') : 'body';
      for (let i = 0; i < geos.length; i++) {
        const sm = model.submeshes[i], geo = geos[i];
        // the starter clothes take the item's own colours in the game, never the character's: its `tints` when the
        // look carries them, else none (the item sets none, or they are not passed): no tint layers, the texture as is
        const desc = item && !tints ? untinted(materialOf(sm)) : materialOf(sm);
        const hasColor = !!geo.getAttribute('color');
        const id = typeof sm.material === 'string' ? sm.material : desc.guid ?? desc.name ?? `${part.model}#${i}`;
        const flags = [...(sm.flags ?? [])].sort().join(',');
        for (const pass of passesOf(desc)) {
          const mk = `${s.artGen}:${id}|${flags}|${pass}|${gslot}|${hasColor ? 'c' : ''}|${who}`;
          held.push(['mat', mk]);
          const mat = await matPool.get(mk, () => makeMaterial(desc, pass, gslot, hasColor, tints));
          const skinned = !!geo.getAttribute('skinIndex') && !!skeleton && ownSkeleton && !s.art.posed && !s.draw?.posed;
          const mesh = skinned ? new THREE.SkinnedMesh(geo, mat) : new THREE.Mesh(geo, mat);
          if (skinned) mesh.bind(skeleton, new THREE.Matrix4());
          mesh.frustumCulled = false;
          mesh.name = `${part.slot}:${desc.name ?? i}:${pass}`;
          if (pass === 'blend') mesh.renderOrder = 1;
          setMorphs(mesh, part.morphs);
          meshes.push(mesh);
        }
      }
      return { meshes, held };
    } catch (e) {
      release(held);
      throw e;
    }
  }
  /** Finds a game material in the character art by index key, GUID (with or without braces, any case) or name. */
  function findArtMaterial(ref) {
    const mats = s.art?.materials;
    if (!mats || typeof ref !== 'string') return null;
    const raw = ref.trim();
    if (!raw) return null;
    if (mats[raw]) return { id: raw, mat: mats[raw] };
    const norm = raw.replace(/^\{|\}$/g, '').toLowerCase();
    for (const [id, mat] of Object.entries(mats)) {
      if (!mat || typeof mat !== 'object') continue;
      if (id.toLowerCase() === norm) return { id, mat };
      if (typeof mat.guid === 'string' && mat.guid.replace(/^\{|\}$/g, '').toLowerCase() === norm) return { id, mat };
      if (typeof mat.name === 'string' && mat.name.toLowerCase() === norm) return { id, mat };
    }
    return null;
  }
  /** The render flags any submesh in the character art uses with `matId` (e.g. DoubleSided, AlphaTested, HashedAlpha). */
  function submeshFlagsFor(matId) {
    for (const m of Object.values(s.art?.models ?? {})) {
      for (const sm of m?.submeshes ?? []) {
        if (sm?.material === matId && Array.isArray(sm.flags) && sm.flags.length) return sm.flags;
      }
    }
    return null;
  }
  /** The target material ref a mod part's `materials` mapping gives to a glTF piece: its name as the file spells it (the cook
   *  compares it so), else "*". */
  function mappedMaterialRef(materials, materialName) {
    if (!materials || typeof materials !== 'object') return null;
    if (materialName && typeof materials[materialName] === 'string') return materials[materialName];
    return typeof materials['*'] === 'string' ? materials['*'] : null;
  }
  /** A mod part's meshes: its glTF (gltf.js) skinned on the character's skeleton in the still pose. When `part.materials`
   *  maps a piece's material name (or "*") to a game material in the character art, draws that piece with the game's
   *  material shader (tinting skin, eyebrows, eyes and hair/beard gradients like the body). */
  async function buildModPart(part) {
    const held = [], meshes = [];
    const sk = poseOf(s.art, s.draw?.gender).skeleton;
    if (!skeleton || !sk) throw new Error("a mod model goes on the character's skeleton, and this art has none");
    const at = s.draw?.editor ?? editorBase;
    if (!at) throw new Error('no address for mod models (scene.model.urls.editor)');
    const key = `${s.artGen}:${part.model}|${part.attach ?? ''}|${part.bones ? part.rig ?? 'own' : ''}|${at}`;
    held.push(['mod', key]);
    try {
      const model = await modPool.get(key, async () => (await import('./gltf.js')).loadModModel({
        url: part.url, attach: part.attach, bones: !!part.bones, rig: part.rig ?? null, skeleton: sk, read: (path, max) => art.bytes(path, at, max),
      }));
      const gslot = part.gradient === 'beard' ? 'beard' : 'hair';
      const item = part.tint === 'item';
      const tints = item ? part.tints ?? null : null;
      const who = item ? (tints ? `item:${tints.flat().join(',')}` : 'item') : 'body';
      for (const pc of model.pieces) {
        const ref = mappedMaterialRef(part.materials, pc.materialName);
        const found = ref ? findArtMaterial(ref) : null;
        if (found) {
          // the game's material is lit by vertex normals: a file without them gets its own worked out, as the cook does
          if (!pc.geometry.getAttribute('normal')) pc.geometry.computeVertexNormals();
          const smFlags = submeshFlagsFor(found.id);
          const baseDesc = materialDesc(found.mat, smFlags);
          const desc = item && !tints ? untinted(baseDesc) : baseDesc;
          const hasColor = !!pc.geometry.getAttribute('color');
          const flags = [...(smFlags ?? [])].sort().join(',');
          for (const pass of passesOf(desc)) {
            const mk = `${s.artGen}:${found.id}|${flags}|${pass}|${gslot}|${hasColor ? 'c' : ''}|${who}`;
            held.push(['mat', mk]);
            const mat = await matPool.get(mk, () => makeMaterial(desc, pass, gslot, hasColor, tints));
            const mesh = new THREE.SkinnedMesh(pc.geometry, mat);
            mesh.bind(skeleton, new THREE.Matrix4());
            mesh.frustumCulled = false;
            mesh.name = `${part.slot}:mod:${pc.name}:${desc.name ?? found.id}:${pass}`;
            if (pass === 'blend') mesh.renderOrder = 1;
            setMorphs(mesh, part.morphs);
            meshes.push(mesh);
          }
          continue;
        }
        const mesh = new THREE.SkinnedMesh(pc.geometry, pc.material);
        mesh.bind(skeleton, new THREE.Matrix4());
        mesh.frustumCulled = false;
        mesh.name = `${part.slot}:mod:${pc.name}`;
        setMorphs(mesh, part.morphs);
        meshes.push(mesh);
      }
      return { meshes, held };
    } catch (e) {
      release(held);
      throw e;
    }
  }
  const buildAny = (part, jointCount) => (part.kind === 'gltf' ? buildModPart(part) : buildPart(part, jointCount));
  function release(held) {
    for (const [pool, key] of held) ({ geo: geoPool, mat: matPool, tex: texPool, mod: modPool })[pool].release(key);
  }
  // when a material is freed, the textures it held go back too
  matPool.free = (mat) => { const h = mat.userData.kilnTextures; disposeMaterial(mat); if (h) { release(h); texPool.trim(); } };

  function setMorphs(mesh, morphs) {
    const dict = mesh.morphTargetDictionary;
    if (!dict || !mesh.morphTargetInfluences) return;
    mesh.morphTargetInfluences.fill(0);
    // by the flag's name in any case (a mod's glTF may spell its targets `female`; the game matches them so, the cook too)
    const at = new Map(Object.entries(dict).map(([k, i]) => [k.toLowerCase(), i]));
    for (const [name, w] of Object.entries(morphs ?? {})) {
      const i = at.get(name.toLowerCase());
      if (i !== undefined) mesh.morphTargetInfluences[i] = Math.min(1, Math.max(0, Number(w) || 0));
    }
  }

  // ---- the skeleton in the still pose ----
  function ensureSkeleton(gender) {
    const { pose, skeleton: sk, skeletonId } = poseOf(s.art, gender);
    if (!sk) return null;
    if (skeleton && skeletonId !== s.skeletonId) return skeleton;  // one skeleton per view (the player's)
    s.skeletonId = skeletonId;
    const skin = skinMatrices(sk, pose);
    if (!skeleton) {
      bones = skin.map((_, i) => { const b = new THREE.Bone(); b.name = `j${i}`; b.matrixAutoUpdate = false; body.add(b); return b; });
      skeleton = new THREE.Skeleton(bones, bones.map(() => new THREE.Matrix4()));
    }
    skin.forEach((m, i) => { if (bones[i]) { bones[i].matrix.fromArray(m); bones[i].matrixWorldNeedsUpdate = true; } });
    return skeleton;
  }

  // ---- colours ----
  const setVec = (u, v) => u.value.set(v[0], v[1], v[2]);
  async function colourState(c, reports = []) {
    const pack = options.tintPacking ?? 'linear';
    // the instance's bytes as the game has them (FORMAT.md `tint`), else a linear colour packed like them
    const tint = (x) => (Array.isArray(x?.bytes) ? x.bytes.slice(0, 3).map((b) => b / 255) : tintBytes(lin(x), pack));
    const out = { tints: [tint(c?.skin), tint(c?.eyebrows), tint(c?.eyes)], grads: {} };
    for (const slot of ['hair', 'beard']) {
      const v = c?.[slot];
      if (v?.gradient) {
        const key = texKey(v.gradient, true, true);
        try {
          out.grads[slot] = { mode: 1, key, tex: await texture(v.gradient, true, true) };
        } catch (e) {
          // a missing or broken gradient: the strands keep their own grey (as the game draws a colour without one)
          texPool.release(key);
          s.stats.missing++;
          reports.push({ slot, part: `${slot} colour gradient ${v.gradient}`, why: e?.message ?? String(e), drawn: null });
          out.grads[slot] = { mode: 0 };
        }
      } else if (v?.stops) {
        const key = `stops:${JSON.stringify(v.stops)}`;
        out.grads[slot] = { mode: 1, key, tex: await texPool.get(key, () => gradientTexture(v.stops)) };
      } else if (lin(v) || v?.bytes) out.grads[slot] = { mode: 2, flat: tint(v) };
      else out.grads[slot] = { mode: 0 };
    }
    return out;
  }
  function applyColours(cs) {
    setVec(U.kTintColor0, cs.tints[0]); setVec(U.kTintColor1, cs.tints[1]); setVec(U.kTintColor2, cs.tints[2]);
    for (const slot of ['hair', 'beard']) {
      const g = cs.grads[slot], cap = slot === 'hair' ? 'Hair' : 'Beard';
      U[`kGradMode${cap}`].value = g.mode;
      U[`kGrad${cap}`].value = g.tex ?? null;
      if (g.flat) setVec(U[`kFlat${cap}`], g.flat);
      // the new gradient is held already (colourState); the old one goes back (the same key: net one hold)
      if (s.grads[slot]) texPool.release(s.grads[slot]);
      s.grads[slot] = g.key ?? null;
    }
  }

  // ---- the camera ----
  function viewOf(name) {
    const n = VIEW_NAMES[name] ?? name;
    const v = s.art?.views ?? {};
    return v[n] ?? PLAIN_VIEWS[n] ?? v.fullBody ?? PLAIN_VIEWS.fullBody;
  }
  const targetCamera = () => creatorCamera(viewOf(s.view ?? 'body'), { centre: options.centre ?? true, zoom: s.zoom, height: drawnHeight(s.shape?.height), yawSign: s.art?.yawSign ?? -1 });
  function applyCamera(c) {
    camera.position.set(...c.position);
    camera.fov = c.fov;
    camera.lookAt(...c.target);
    camera.updateProjectionMatrix();
  }
  function retarget(glide) {
    const to = targetCamera();
    if (glide && s.cam && !reduced) s.tween = { from: s.cam, to, t0: performance.now(), ms: 320 };
    else { s.tween = null; s.cam = to; applyCamera(to); }
  }

  // ---- drawing ----
  function frame(now) {
    s.raf = 0;
    if (s.disposed || s.lost || !s.active || !s.width || !s.height) return;
    if (!s.ready && !s.readyPending) return;  // the stand-in shows until the whole character is there
    let more = false;
    if (s.tween) {
      const t = Math.min(1, ((now ?? performance.now()) - s.tween.t0) / s.tween.ms);
      s.cam = mixCamera(s.tween.from, s.tween.to, t);
      applyCamera(s.cam);
      if (t >= 1) s.tween = null; else more = true;
    }
    renderer.render(scene3, camera);
    s.frames++;
    canvas.dataset.frames = String(s.frames);
    s.dirty = more;
    if (more) s.raf = requestAnimationFrame(frame);
    if (s.readyPending) { s.readyPending = false; s.ready = true; canvas.style.visibility = ''; ctx.ready?.(); }
  }
  function invalidate() {
    s.dirty = true;
    if (s.active && s.width && s.height && !s.raf && !s.disposed && !s.lost) s.raf = requestAnimationFrame(frame);
  }
  const fail = (e) => {
    if (s.disposed) return;
    const err = e instanceof Error ? e : new Error(String(e));
    // a file the art names that could not be read, a parse error: the art is there but this look did not load
    if (!err.code) err.code = 'load';
    ctx.fail?.(err);
  };

  /** The art's index: read again at every look (art.index() is the loaded one, no fetch), normalised once per index. */
  async function ensureArt() {
    const raw = await art.index();
    if (!raw) throw cantDraw('no-art', "can't draw here: there is no character art on this PC");
    if (raw !== s.artRaw) { s.art = normaliseArt(raw); s.artRaw = raw; s.artGen++; }
    return s.art;
  }

  async function resolveDraw(scene) {
    if (!options.resolve && scene?.model == null && scene?.modelState === 'loading') return WAIT;
    if (!options.resolve && scene?.model == null && scene?.modelState === 'none') throw cantDraw('no-art', "can't draw here: there is no character art on this PC");
    await ensureArt();
    const d = options.resolve ? await options.resolve(scene, s.art, s.artRaw) : undefined;
    if (d !== undefined) return normaliseDraw(d, scene?.base);
    if (scene?.model) return normaliseDraw(scene.model, scene.base);
    if (scene?.draw) return normaliseDraw(scene.draw, scene.base);
    return Array.isArray(s.artRaw?.parts) ? drawOfSpike(s.artRaw) : null;
  }

  /** What a part draws: its model (a mod's: its file, joint and mapped game materials) and the colours its materials take. */
  const identity = (p) => {
    const mats = p.materials ? Object.keys(p.materials).sort().map((k) => `${k}=${p.materials[k]}`).join(';') : '';
    return `${s.artGen}|${p.model}|${p.attach ?? ''}|${p.bones ? p.rig ?? 'own' : ''}|${mats}|${p.gradient}|${p.tint}:${p.tints ? p.tints.flat().join(',') : ''}`;
  };
  const label = (p) => (p.kind === 'gltf' ? `mod model ${p.url}` : `model ${p.model}`);

  /** Applies a draw: builds the parts that changed, then swaps them in at once (no half-dressed frames). A part that can't
   *  be drawn (its model missing from the art, a broken file, a mod model refused or failing) gives way to the game's own
   *  part for its slot (format.js gamePartFor), else its slot stays empty; each is reported (console, debug.stats().reports)
   *  and the rest of the character is drawn. */
  async function applyDraw(scene, gen) {
    const draw = await resolveDraw(scene);
    if (gen !== s.gen || s.disposed || draw === WAIT) return;
    if (!draw) throw cantDraw('no-art', "can't draw here: there is no character art for this look");
    s.draw = draw;
    if (!s.art.posed && !draw.posed) ensureSkeleton(draw.gender);
    const jointCount = jointCountOf(poseOf(s.art, draw.gender).skeleton) || Infinity;
    const reports = [];
    const insteadOf = (p, why, tried) => {
      const next = gamePartFor(s.artRaw, draw, p, tried);
      reports.push({ slot: p.slot, part: label(p), why, drawn: next ? `model ${next.model} (${next.source}${next.item ? ` ${next.item}` : ''})` : null });
      return next;
    };
    const { ok, missing } = partsToDraw(draw, s.art);
    const want = new Map(ok.map((p) => [p.slot, p]));
    for (const p of missing) {
      const next = insteadOf(p, 'its model is not in the character art', new Set([p.model]));
      if (next && !want.has(p.slot)) want.set(p.slot, next);
    }
    const built = new Map(), kept = new Map(), toRelease = [];
    try {
      const [cs] = await Promise.all([
        colourState(draw.colours, reports),
        ...[...want].map(async ([slot, p]) => {
          const tried = new Set();
          for (let cand = p; cand && !tried.has(cand.model);) {
            tried.add(cand.model);
            const id = identity(cand), cur = s.parts.get(slot);
            if (cur && cur.id === id) { kept.set(slot, cand); return; }
            try {
              built.set(slot, { id, part: cand, ...(await buildAny(cand, jointCount)) });
              s.stats.builds++;
              return;
            } catch (e) {
              if (gen !== s.gen || s.disposed) return;
              cand = insteadOf(cand, e?.message ?? String(e), tried);
            }
          }
        }),
      ]);
      if (gen !== s.gen || s.disposed) {
        for (const b of built.values()) toRelease.push(...b.held);
        for (const g of Object.values(cs.grads)) if (g.key) toRelease.push(['tex', g.key]);
        return;
      }
      if (!built.size && !kept.size) {
        for (const g of Object.values(cs.grads)) if (g.key) toRelease.push(['tex', g.key]);
        throw cantDraw('undrawable', `can't draw here: none of this look's parts could be drawn (${reports.map((r) => `${r.slot}: ${r.why}`).join('; ') || 'it has none'})`);
      }
      // swap: new parts in, old parts out (a slot that could not be drawn now too), morphs and colours set, one frame
      for (const [slot, cur] of s.parts) {
        if (kept.has(slot)) continue;
        for (const m of cur.meshes) body.remove(m);
        toRelease.push(...cur.held);
        s.parts.delete(slot);
      }
      for (const [slot, b] of built) { for (const m of b.meshes) body.add(m); s.parts.set(slot, b); }
      for (const [slot, p] of kept) s.parts.get(slot).part = p;
      for (const cur of s.parts.values()) for (const m of cur.meshes) setMorphs(m, cur.part.morphs);
      for (const [slot, cur] of s.parts) {
        for (const mat of new Set(cur.meshes.map((m) => m.material))) {
          const lacking = mat.userData.kilnLacking;
          if (lacking) reports.push({ slot, part: `material ${mat.name.replace(/:(opaque|blend)$/, '')}`, why: `its ${lacking.join(', ')} map${lacking.length > 1 ? 's' : ''} could not be read`, drawn: 'the material without them' });
        }
      }
      s.reports = reports;
      try { ctx.report?.(reports.map((r) => ({ ...r }))); } catch { /* the host's own */ }
      if (reports.length) console.warn(`Character view: ${reports.map((r) => `${r.slot}: ${r.part} not drawn (${r.why}); ${r.drawn ? `drawing the game's ${r.drawn}` : 'nothing drawn there'}`).join(' | ')}`);
      applyColours(cs);
      const shape = draw.shape ?? scene.shape ?? null;  // lane 3's model carries the look's Shape as {height, width}
      setShape(shape);
      if (!s.cam) retarget(false);
      if (!s.ready) { s.readyPending = true; await precompile(); }
      if (gen !== s.gen || s.disposed) return;
      invalidate();
    } catch (e) {
      for (const b of built.values()) toRelease.push(...b.held);
      throw e;
    } finally {
      release(toRelease);
      files.clear();
      geoPool.trim(); matPool.trim(); texPool.trim(); modPool.trim();
    }
  }
  async function precompile() {
    try { if (typeof renderer.compileAsync === 'function') await renderer.compileAsync(scene3, camera); } catch { /* compiled at the first frame */ }
  }
  function setShape(shape) {
    const h = Number(shape?.height) > 0 ? Number(shape.height) : 1, w = Number(shape?.width) > 0 ? Number(shape.width) : h;
    if (sameJson(s.shape, { height: h, width: w })) return;
    s.shape = { height: h, width: w };
    body.scale.setScalar(drawnHeight(h));  // Height on every axis; the width (the game's from 0.2.0-dev.33.34) isn't drawn here.
    retarget(false);
  }

  // the scene fields a draw depends on (the editor keeps them as the same objects while only the view or the turn changes)
  const DRAW_FIELDS = ['model', 'modelState', 'look', 'base', 'mods', 'colors', 'styles', 'parts', 'shape', 'draw'];
  let lastDrawScene = null;
  function update(scene) {
    if (s.disposed) return;
    s.scene = scene;
    if (s.lost) return;  // drawn again from the art when the context comes back
    const first = s.view == null;
    const view = scene.view ?? 'body';
    if (view !== s.view) { s.view = view; s.zoom = 1; if (s.cam) retarget(!first); }
    const yaw = Number(scene.yaw) || 0;
    if (yaw !== s.yaw) { s.yaw = yaw; turn.rotation.y = yaw; }
    invalidate();
    // a turn or a camera change draws one frame; only a changed look builds again
    if (lastDrawScene && DRAW_FIELDS.every((k) => scene[k] === lastDrawScene[k])) return;
    lastDrawScene = scene;
    const gen = ++s.gen;
    s.drawing = applyDraw(scene, gen).then(() => {}, (e) => {
      if (gen !== s.gen || s.disposed) return;
      if (!s.ready) fail(e);
      else console.warn('Character view: this look could not be drawn; keeping the last one.', e);
    });
  }

  function resize(w, h, dpr = 1) {
    if (s.disposed) return;
    s.width = Math.max(0, Math.floor(w)); s.height = Math.max(0, Math.floor(h));
    if (!s.width || !s.height) return;
    let pr = Math.min(dpr || 1, gpu.software ? 1 : (options.maxPixelRatio ?? 2));
    const cap = options.maxPixels ?? 2.4e6;
    if (s.width * s.height * pr * pr > cap) pr = Math.sqrt(cap / (s.width * s.height));
    renderer.setPixelRatio(pr);
    renderer.setSize(s.width, s.height, false);
    camera.aspect = s.width / s.height;
    camera.updateProjectionMatrix();
    stage.update(camera.aspect);
    invalidate();
  }

  function active(on) {
    if (s.disposed) return;
    s.active = !!on;
    if (!s.active) { if (s.raf) cancelAnimationFrame(s.raf); s.raf = 0; return; }
    if (s.dirty) invalidate();
  }

  const onWheel = (e) => {
    if (ctx.compact || !s.ready) return;
    const z = clampZoom(s.zoom * Math.exp(e.deltaY * 0.0015));
    if (Math.abs(z - s.zoom) < 1e-6) return;  // at a limit: the page scrolls
    e.preventDefault();
    s.zoom = z;
    retarget(false);
    invalidate();
  };
  host.addEventListener('wheel', onWheel, { passive: false });
  // A lost WebGL context (a GPU reset, a driver update, the system taking it back): the view asks for it back
  // (preventDefault), hides its canvas and draws again from the art when it returns; if it does not come back within
  // `lostWaitMs`, the stand-in takes over (ctx.fail). No timer runs otherwise.
  const onLost = (e) => {
    e.preventDefault();
    if (s.disposed || s.lost) return;
    s.lost = true;
    if (s.raf) cancelAnimationFrame(s.raf);
    s.raf = 0;
    canvas.style.visibility = 'hidden';
    // the stand-in meanwhile, never an empty stage (the next whole frame calls ctx.ready again)
    try { ctx.waiting?.(); } catch { /* the host's own */ }
    console.warn('Character view: the WebGL context was lost; waiting for it to come back.');
    s.lostTimer = setTimeout(() => { s.lostTimer = 0; fail(cantDraw('context-lost', 'the WebGL context was lost and did not come back')); }, options.lostWaitMs ?? 3000);
  };
  const onRestored = () => {
    if (s.disposed || !s.lost) return;
    clearTimeout(s.lostTimer);
    s.lostTimer = 0;
    s.lost = false;
    s.restored++;
    // three made its GL state anew (its own listener ran first); every GPU object of the view went with the old context:
    // drop them all and build the character again from the art, as at the first mount (the canvas shows at its first frame)
    s.gen++;
    for (const cur of s.parts.values()) for (const m of cur.meshes) body.remove(m);
    s.parts.clear();
    s.grads = { hair: null, beard: null };
    U.kGradHair.value = null; U.kGradBeard.value = null;
    matPool.clear(); geoPool.clear(); texPool.clear(); modPool.clear();
    stage.dispose();
    stage = buildStage(renderer, scene3, look);
    stage.update(camera.aspect);
    s.ready = false; s.readyPending = false;
    lastDrawScene = null;
    if (s.scene) update(s.scene);
  };
  canvas.addEventListener('webglcontextlost', onLost);
  canvas.addEventListener('webglcontextrestored', onRestored);

  /** three r187's DFG lookup table: one module-wide texture every physical material samples. Each renderer that uploads it
   *  hangs a 'dispose' listener on it that only its dispose removes, so a view that left it would keep its renderer alive
   *  (a leak per editor visit). Disposing it frees ours; another live view uploads the 16x16 again at its next frame. */
  function sharedLut() {
    for (const cur of s.parts.values()) for (const m of cur.meshes) {
      const lut = renderer.properties.get(m.material)?.uniforms?.dfgLUT?.value;
      if (lut?.isTexture) return lut;
    }
    return null;
  }

  function dispose() {
    if (s.disposed) return;
    s.disposed = true;
    s.gen++;
    if (s.raf) cancelAnimationFrame(s.raf);
    host.removeEventListener('wheel', onWheel);
    canvas.removeEventListener('webglcontextlost', onLost);
    canvas.removeEventListener('webglcontextrestored', onRestored);
    clearTimeout(s.lostTimer);
    const lut = sharedLut();
    for (const cur of s.parts.values()) for (const m of cur.meshes) body.remove(m);
    s.parts.clear();
    matPool.clear(); geoPool.clear(); texPool.clear(); modPool.clear();
    skeleton?.dispose();
    for (const b of bones) body.remove(b);
    white.dispose();
    stage.dispose();
    lut?.dispose();
    // what is still allocated after the view freed its own (tests expect none: three's info counts live objects)
    debug.leftover = { ...renderer.info.memory };
    renderer.renderLists.dispose();
    renderer.dispose();
    renderer.forceContextLoss();
    canvas.remove();
  }

  const debug = {
    stats: () => ({
      frames: s.frames, ready: s.ready, active: s.active, gpu, view: s.view, zoom: s.zoom, yaw: s.yaw, shape: s.shape,
      memory: { ...renderer.info.memory }, programs: renderer.info.programs?.length ?? 0, textures: { ...s.stats },
      pools: { geometries: geoPool.size, materials: matPool.size, textures: texPool.size, mods: modPool.size },
      parts: [...s.parts].map(([slot, p]) => ({ slot, model: p.part.model, kind: p.part.kind, source: p.part.source ?? null, tint: p.part.tint, tints: p.part.tints ?? null, meshes: p.meshes.map((m) => m.name) })),
      reports: s.reports.map((r) => ({ ...r })), lost: s.lost, restored: s.restored,
      camera: s.cam, glide: s.tween ? { to: s.tween.to, ms: s.tween.ms } : null, uniforms: { skin: U.kTintColor0.value.toArray(), eyebrows: U.kTintColor1.value.toArray(), eyes: U.kTintColor2.value.toArray(), hairMode: U.kGradModeHair.value, beardMode: U.kGradModeBeard.value },
    }),
    /** Resolves once the last look given to update() is settled on the stage: drawn (its parts, fallbacks and reports in
     *  stats()), kept from before because it could not be drawn, or handed to the stand-in. A look that comes while one is
     *  being built is waited for too. Tests read the view after this, never after a fixed wait (a slow fetch outlasts it). */
    async drawn() { let p; do { p = s.drawing; await p; } while (p !== s.drawing); },
    setDebug(mode) { U.kDebug.value = DEBUG_MODES[mode] ?? 0; invalidate(); },
    /** The stage built again with these LOOK overrides on top of the view's (the fidelity test's lighting search). */
    setLook(patch) {
      stage.dispose();
      stage = buildStage(renderer, scene3, { ...look, ...(patch ?? {}) });
      stage.update(camera.aspect);
      invalidate();
    },
    /** An explicit camera {position, target, fov} (maths.js tileCamera's, a close-up) until the next view change. */
    setCamera(c) { s.tween = null; s.cam = c; applyCamera(c); invalidate(); },
    /** Draws now and reads the drawing buffer (bottom-left origin, device pixels), for tests and the PC's seam check. */
    readPixels(x, y, w = 1, h = 1) {
      renderer.render(scene3, camera);
      const out = new Uint8Array(w * h * 4);
      const g = renderer.getContext();
      g.readPixels(x, y, w, h, g.RGBA, g.UNSIGNED_BYTE, out);
      return Array.from(out);
    },
    size: () => { const v = new THREE.Vector2(); renderer.getDrawingBufferSize(v); return [v.x, v.y]; },
    /** A vertex of a part's first mesh as drawn, in the character's model space: its morphs, then its skin. */
    skinnedPoint(slot, vertex) {
      const m = s.parts.get(slot)?.meshes[0];
      if (!m) return null;
      scene3.updateMatrixWorld(true);
      if (m.isSkinnedMesh) m.skeleton.update();
      return m.getVertexPosition(vertex, new THREE.Vector3()).toArray();
    },
    /** A point of the character (its model space: before the turn and the body size) -> drawing-buffer pixels (bottom-left origin). */
    project(p) {
      scene3.updateMatrixWorld(true);
      const v = new THREE.Vector3(...p).applyMatrix4(body.matrixWorld).project(camera);
      const [w, h] = debug.size();
      return [Math.round((v.x * 0.5 + 0.5) * w), Math.round((v.y * 0.5 + 0.5) * h)];
    },
    morphs: (slot) => (s.parts.get(slot)?.meshes ?? []).map((m) => (m.morphTargetDictionary
      ? Object.fromEntries(Object.entries(m.morphTargetDictionary).map(([k, i]) => [k, m.morphTargetInfluences[i]])) : {})),
    renderer, scene: scene3, camera,
  };

  return { update, resize, active, dispose, debug };
}
