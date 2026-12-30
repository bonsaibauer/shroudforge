import { fetchArtwork } from '../../native-art.jsx';
// SPDX-License-Identifier: MIT
// The character view's entry: a LookViewport.jsx renderer whose three.js part (CharacterView.js, 151 KB gzipped with
// three) loads on the first mount, so the launcher and the editor's other pages never download it.
//
//   registerCharacterView(options?, {fallback}?) -> unregister()   the newest registered renderer wins (LookViewport.jsx)
//   characterViewRenderer(options?) -> {name, mount}     the renderer object itself
// options: CharacterView.js's (art, resolve, look, tintPacking, debug, textures, software, editorBase, lostWaitMs, centre,
// maxPixelRatio, maxPixels), and `status` (LookViewport.jsx: a store {subscribe, get, act} saying when the view may
// draw and what the stand-in says otherwise; the launcher's components/CharacterPreview.tsx feeds it). In a dev build,
// localStorage `kiln.char3d.textures` = 'fallback' forces the 8-bit pictures (a GPU without the BC extensions: the
// Linux/Deck case when WebKitGTK lacks them), `kiln.char3d.debug` a debug view. The default art is the launcher's
// character Game art (kiln-asset protocol, `character/`, FORMAT.md of lane char3d-art), its index fetched here; the
// editor passes the one it loaded already: registerCharacterView({ art: artSource({ index: () => lookData().index?.raw
// }) }) (look-parts.js, lane char3d-parts).
import { registerLookRenderer } from '../LookViewport.jsx';
import { ASSET_BASE } from '../../src/platform.js';

export const CHARACTER_VIEW = 'character-3d';

/** The character art's address: the editor art's with `editor/` swapped for `character/` (FORMAT.md section 1; lane
 *  char3d-parts look-parts.js lookBases does the same), so dev serves `/assets-local/character/`. */
export const ART_BASE = String(ASSET_BASE).replace(/editor\/?$/, 'character/');

/** Reads a file of the art; with `max`, refuses one that is bigger before holding more of it than that. */
export async function fetchBounded(url, max = Infinity) {
  const r = await fetchArtwork(url, max);
  if (!r.ok) throw new Error(`character art: ${url} answered ${r.status}`);
  const too = () => new Error(`character art: ${url} is more than ${max} bytes`);
  if (Number(r.headers.get('content-length')) > max) throw too();
  if (!Number.isFinite(max) || !r.body?.getReader) {
    const b = await r.arrayBuffer();
    if (b.byteLength > max) throw too();
    return b;
  }
  const reader = r.body.getReader(), parts = [];
  let got = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    got += value.byteLength;
    if (got > max) { reader.cancel().catch(() => {}); throw too(); }
    parts.push(value);
  }
  const out = new Uint8Array(got);
  let o = 0;
  for (const p of parts) { out.set(p, o); o += p.byteLength; }
  return out.buffer;
}

/**
 * Where the character art is read from. `index`: a function giving the loaded index (lane char3d-parts' look-parts.js
 * `() => lookData().index?.raw`, so the index is fetched once for the editor), or a file name under `base` to fetch.
 * Every file the index names is relative to `base`, or to the look's own prefix (scene.model.urls.art) when it has one;
 * a mod's model is relative to `editor` (the editor art's address: kiln-manage gameart::modded_looks copies them to its
 * `modded/looks/`), or to the look's `urls.editor`. `bytes(path, at, max)` refuses a file above `max` bytes.
 */
export function artSource({ base = ART_BASE, editor = ASSET_BASE, index = 'index.json', fetchBytes } = {}) {
  const get = fetchBytes ?? fetchBounded;
  let idx = null;
  return {
    base,
    editor,
    index() {
      if (typeof index === 'function') return index();
      idx ??= Promise.resolve(get(base + index)).then((b) => {
        try { return JSON.parse(new TextDecoder().decode(b)); } catch (e) { throw new Error(`character art: ${base + index} is not an index (${e.message})`); }
      });
      idx.catch(() => { idx = null; });  // a failed read is tried again by the next view
      return idx;
    },
    bytes: (path, at, max) => get((at ?? base) + path, max),
  };
}

/** The renderer object for registerLookRenderer. A failure to load three.js or to start WebGL2 brings the stand-in back
 *  (ctx.fail), with the reason in the console and its `code` (preview-state.js FAIL_LINES) for the stand-in's line. */
export function characterViewRenderer(options = {}) {
  const { status, ...rest } = options;
  const opts = { ...devSwitches(), ...rest, art: rest.art ?? artSource() };
  return {
    name: CHARACTER_VIEW,
    ...(status ? { status } : {}),
    mount(host, scene, ctx) {
      if (typeof WebGL2RenderingContext === 'undefined') throw Object.assign(new Error("can't draw here: this window has no WebGL2"), { code: 'no-webgl' });
      let inst = null, dead = false;
      const last = {};  // the latest call of each kind while three.js loads
      const call = (k, ...a) => {
        if (inst) inst[k]?.(...a);
        else last[k] = a;
      };
      import('./CharacterView.js').then((m) => {
        if (dead) return;
        try {
          inst = m.mountCharacterView(host, scene, ctx, opts);
          if (!last.update) last.update = [scene];
          for (const k of ['resize', 'active', 'update']) if (last[k]) inst[k](...last[k]);
        } catch (e) {
          inst = null;
          ctx.fail(e);
        }
      }, (e) => { if (!dead) ctx.fail(Object.assign(e instanceof Error ? e : new Error(String(e)), { code: e?.code ?? 'load' })); });
      const handle = {
        update: (s) => call('update', s),
        resize: (w, h, dpr) => call('resize', w, h, dpr),
        active: (on) => call('active', on),
        dispose() { dead = true; const i = inst; inst = null; i?.dispose(); },
        /** The view's test and diagnostics hooks once it has loaded (CharacterView.js `debug`). */
        get debug() { return inst?.debug ?? null; },
      };
      // dev builds: the look editor's tests reach the view through its element (never in a release build)
      if (import.meta.env?.DEV) host.__char3d = handle;
      return handle;
    },
  };
}

/** The dev build's debug switches (never in a release build): localStorage `kiln.char3d.textures` ('fallback') and
 *  `kiln.char3d.debug` (a material.js DEBUG_MODES name). */
function devSwitches() {
  if (!import.meta.env?.DEV) return {};
  try {
    const out = {};
    const t = globalThis.localStorage?.getItem('kiln.char3d.textures');
    if (t === 'fallback') out.textures = 'fallback';
    const d = globalThis.localStorage?.getItem('kiln.char3d.debug');
    if (d) out.debug = d;
    return out;
  } catch {
    return {};
  }
}

/** Registers the character view as the look editor's renderer (`how`: registerLookRenderer's, {fallback}). */
export const registerCharacterView = (options, how) => registerLookRenderer(characterViewRenderer(options), how);
