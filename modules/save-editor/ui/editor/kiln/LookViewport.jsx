// SPDX-License-Identifier: MIT
// The character viewport of the look editor (Appearance.jsx): a large view of the character, with the creator's camera
// views (body, head, eyes) and turning by drag. It draws through a renderer when one is registered (the character preview
// study lane: `registerLookRenderer`), else a clean stand-in figure drawn here from the look's colours and styles.
//
// The interface, for a renderer (the character preview, route A of dev33/out/char-preview-study/REPORT.md):
//   registerLookRenderer({ name, mount(host, scene, ctx) => instance, status? }, { fallback }?) -> unregister()
//            the newest wins; unregistering one brings back the one before. `fallback` registers beneath every other
//            (the launcher's character view, components/CharacterPreview.tsx: a test's or a mod's renderer still wins)
//   instance = { update(scene), resize?(width, height, dpr), active?(on), dispose() }
//   ctx      = { compact, reducedMotion, ready(), fail(error), waiting(), report(reports) }
//   status   (optional) a store {subscribe(f) -> off, get() -> {state, draw, line, action, progress}, act(action)}: when the
//            renderer may mount at all (draw false: the game is running, no WebGL, no character art yet; the stand-in
//            stays) and the one short sentence the stage then shows (`line`, an i18n key) with its button (`action`,
//            label editor.look.preview.actions.<action>; act(action) does it) and a progress bar (0..1). The character
//            view's comes from components/CharacterPreview.tsx (char3d/preview-state.js); a renderer without one always
//            mounts
//   scene    = { look, base, mods, colors, styles, parts, places, shape, view, yaw, model, modelState }
//     look    the look a Kiln client draws: the game's ids {body, preset, voice, hair, beard, hairColor, beardColor, skin,
//             eyeBrows, eyes, newProportions} with Kiln's look layer over them (a mod's id where the layer sets one); in a
//             server profile, the ids its names resolve to over the capture's (or the preset's) look
//     base    the game's own bytes under the layer (what a client without the mods draws; `look` when nothing is under)
//     mods    {field: value} the mod looks drawn over the game's, so a renderer finds their meshes and colours (a mod
//             hairstyle's glTF, a mod colour's Color and Tips) in the mods: in a save Kiln's look layer ids (the modded
//             overlay, editor/src/gamedata.js, names the items), in a profile the "mod:block" names; {} for none
//     colors  {skin, hair, beard, eyeBrows, eyes}: '#rrggbb' of the game's swatch or of a mod's colour Kiln has read
//             (modded/looks.json, the save editor), or null (unknown)
//     styles  {hair, beard}: Kiln's style names in English ("Pony Bun"), 'mod' for a mod's, null for none
//     parts   custom body parts {slot: item} or null: in a save the layer's item ids (0 hides the slot), in a profile the
//             names ("mod:block", "none"); places: the parts in mods' places (the layer's Places) or null; shape {height,
//             width, ...} factors or null (the game's size)
//     view    'body' | 'head' | 'eyes': the creator's cameras CREATOR_VIEWS names (characterCustomizationPregame
//             fullBody, head, eyeColorView: FbUiCharacterView lookAt, distance, pitch, yaw, fov). The game's space is
//             left-handed: in three.js the camera's yaw is negated (the study's yaw sign -1)
//     yaw     the player's turn on top of the view, radians, 0 = as the creator's camera shows it; dragging right adds
//             (90 px a radian, arrows 0.35, the Deck's A 45°; Home back to 0). Turn the character's root, not the camera
//             (three.js root.rotation.y = yaw), so that its front follows the pointer
//     model   what to draw, resolved from the above by look-parts.js `resolveModel` against the character art's index
//             (Game art kind `character`, dev33/out/char3d-art/FORMAT.md: `character/index.json`) and the installed
//             mods' looks (kiln-manage gameart::modded_looks: `editor/modded/looks.json`): {format: 1, build, gender,
//             body, preset: {id, n}, mask: [flag], hidden: [slot], parts: [{slot, item, name, source, mod, gradient:
//             'hair' | 'beard' | null (the colour whose gradient it samples), tint: 'body' (the character's skin,
//             eyebrow and eye colours: body slots only) | 'item' (the starter clothes: the item's own colours, which the
//             art does not carry yet; never the skin's), model: {kind: 'game', key: the index's modelId} | {kind:
//             'gltf', url, attach}, morphs: [flag] (weight 1), tints?: [[r, g, b] x 3] (an 'item' part's own three colours,
//             bytes, when the art's `items[].tints` gives them)}], colors: {skin, eyeBrows, eyes: {bytes (the
//             instance's RGBA8 rgb, FORMAT.md `tint`), linear, hex}; hair, beard: {gradient: 'grad/<id>.webp' | null,
//             hex, mod}}, shape, scale: [x, y, z], newProportions, urls: {art, editor}, fallbacks: [{what, why,
//             detail}]}. A part is drawn as given (hidden slots are left out). Files: a model's `index.models[key]`
//             and a gradient are relative to `urls.art`, a mod's glTF url to `urls.editor`; the loaded index itself is
//             look-parts.js `lookData().index.raw` (no second fetch). It is the creator look (bare body, the preset's
//             starter clothes), the game's model choice, morphs and colours; a mod look it can't draw falls back to the
//             game's own (listed in `fallbacks`). null while the art loads (modelState 'loading') or when there is none
//             ('none': no character art or another major format; keep the stand-in, ctx.fail is fine). Only computed
//             while a renderer draws, and only again when the look's content or the data change: the scene's fields keep
//             their objects while their content stays the same (an editor drawing again with the same look sends no
//             update), so `model` can be compared with ===.
//   mount(host, scene, ctx): `host` is an empty element filling the stage; the stand-in stays drawn beneath it until the
//     renderer calls ctx.ready() (its first frame drawn), so loading meshes never shows an empty stage. A renderer that
//     throws in mount must free what it made before it throws.
//   update(scene) runs right after mount and on every change; resize(width, height, dpr) right after mount and whenever
//     the stage's CSS size or the device pixel ratio changes; active(false) while the stage is off screen or the window
//     hidden (stop drawing, pause the idle clip), active(true) when it shows again.
//   ctx.compact: the small still view of a profile's parts list (no turning: draw one frame); ctx.reducedMotion: the
//     player asked for less motion (no idle clip, a still pose).
//   dispose() on unmount, when another renderer is registered, and after a failure: free every GPU resource (geometries,
//     textures, render targets, the context: three's renderer.dispose() and forceContextLoss()).
//   A throw from any call, or ctx.fail(error) (a load that failed later, a lost WebGL context), disposes the renderer and
//   brings the stand-in back for that viewport (onRenderer('placeholder')); the error goes to the console, and its `code`
//   picks the sentence under the stand-in (preview-state.js FAIL_LINES), with "Try again" (mount again), or "Make it
//   now" when the art's own files could not be read (failAction: 'no-art' makes the art again). ctx.waiting()
//   brings the stand-in back while the renderer can't show a frame for a while (a lost WebGL context it may get back);
//   the next ctx.ready() hides it again. ctx.report(reports) lists the parts drawn as the game's instead: a mod's part
//   among them (or a mod look in model.fallbacks) adds the "mod look can't be shown" sentence.
// Events out (props): onView(view) from the view buttons, onYaw(yaw) while turning, onRenderer(name | 'placeholder').
import React from 'react';
import { t, useLanguage } from '../../i18n';
import { ASSET_BASE } from '../src/platform.js';
import { drawnHeight, loadLookData, lookData, resolveModel, subscribeLookData } from './look-parts.js';
import { failAction, failLine, modFallback } from './char3d/preview-state.js';

let renderers = [];
const listeners = new Set();
const topRenderer = () => renderers[renderers.length - 1] ?? null;
/** Registers the renderer the viewports draw with (the newest wins; `fallback`: beneath the others); returns the
 *  function that takes it away (the one before draws again). */
export function registerLookRenderer(r, { fallback = false } = {}) {
  const rest = renderers.filter((x) => x !== r);
  renderers = fallback ? [r, ...rest] : [...rest, r];
  listeners.forEach((f) => f());
  return () => {
    renderers = renderers.filter((x) => x !== r);
    listeners.forEach((f) => f());
  };
}
const useRenderer = () => React.useSyncExternalStore((f) => { listeners.add(f); return () => listeners.delete(f); }, topRenderer);

export const VIEWS = ['body', 'head', 'eyes'];
/** The creator's camera of each view (FbUiCustomizationViews: the save editor and profiles use the pregame set). */
export const CREATOR_VIEWS = { body: 'fullBody', head: 'head', eyes: 'eyeColorView' };

// ---- colours ----
const hex = (c, fallback) => (typeof c === 'string' && /^#[0-9a-f]{6}$/i.test(c) ? c : fallback);
/** `c` mixed toward black (f < 0) or white (f > 0). */
export function shade(c, f) {
  const n = parseInt(c.slice(1), 16);
  const ch = [n >> 16, (n >> 8) & 255, n & 255].map((v) => Math.round(f < 0 ? v * (1 + f) : v + (255 - v) * f));
  return `#${ch.map((v) => v.toString(16).padStart(2, '0')).join('')}`;
}

// ---- the stand-in figure: a simple figure in the look's colours (not the game's model) ----

/** The rough form of a hairstyle from Kiln's style name: none, short, long, tied (bun or ponytail), mohawk. */
export function hairForm(name) {
  const n = (name ?? '').toLowerCase();
  if (!n || /bald/.test(n) && !/balding/.test(n)) return 'none';
  if (/mohawk|fauxhawk/.test(n)) return 'mohawk';
  if (/bun|pony|braid|tied|hanfu/.test(n)) return 'tied';
  if (/long|afro|dread|bob|mid|curly|back/.test(n)) return 'long';
  return 'short';
}
/** The rough form of a beard: none, full, chin, moustache, stubble. */
export function beardForm(name) {
  const n = (name ?? '').toLowerCase();
  if (!n) return 'none';
  if (/stubble/.test(n)) return 'stubble';
  if (/moustache|balbo/.test(n)) return 'moustache';
  if (/goatee|soul|circle|chin/.test(n)) return 'chin';
  return 'full';
}

// The figure is drawn in a 240 x 440 box, feet at y 420. Each view centres the camera on a point and zooms.
const CAMERAS = { body: { x: 120, y: 222, s: 1 }, head: { x: 120, y: 94, s: 2.7 }, eyes: { x: 120, y: 77, s: 6.2 } };

function Figure({ look, colors, styles, shape, yaw = 0, id }) {
  const female = look?.body === 0;
  const skin = hex(colors?.skin, '#c89474');
  const hair = hex(colors?.hair, '#4a3020');
  const beard = hex(colors?.beard, hair);
  const brows = hex(colors?.eyeBrows, shade(hair, -0.15));
  const eyes = hex(colors?.eyes, '#4b6a88');
  const hf = hairForm(styles?.hair);
  const bf = female ? 'none' : beardForm(styles?.beard);
  const c = Math.cos(yaw);
  const back = c < 0;
  const sx = Math.max(0.22, Math.abs(c)) * (back ? -1 : 1);
  const h = drawnHeight(shape?.height);
  // shoulders and hips (half widths): a broader frame for the male body
  const sh = female ? 31 : 38, hip = female ? 30 : 27, waist = female ? 21 : 25;
  const cloth = '#5d4c40', cloth2 = '#3a2f28', boot = '#231b16';
  const g = (k) => `${id}-${k}`;
  return (
    <g className="ke-lv-fig" style={{ transform: `translate(120px, 420px) scale(${h * sx}, ${h}) translate(-120px, -420px)` }}>
      <defs>
        <linearGradient id={g('skin')} x1="0" x2="1">
          <stop offset="0" stopColor={shade(skin, 0.12)} /><stop offset=".55" stopColor={skin} /><stop offset="1" stopColor={shade(skin, -0.28)} />
        </linearGradient>
        <linearGradient id={g('hair')} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor={shade(hair, 0.18)} /><stop offset="1" stopColor={shade(hair, -0.3)} />
        </linearGradient>
        <linearGradient id={g('cloth')} x1="0" x2="1">
          <stop offset="0" stopColor={shade(cloth, 0.1)} /><stop offset="1" stopColor={shade(cloth, -0.3)} />
        </linearGradient>
      </defs>
      <>
          {/* hair behind the head */}
          {hf === 'long' && <path d={`M${120 - 27} 70c-4 40 0 70 6 88h42c6-18 10-48 6-88z`} fill={`url(#${g('hair')})`} />}
          {hf === 'tied' && back && <path d="M112 74c-4 22-2 46 8 62 10-16 12-40 8-62z" fill={`url(#${g('hair')})`} />}
          {/* legs and boots */}
          <path d={`M${120 - hip + 3} 262l-2 82 4 58h18l2-58 4-78z`} fill={cloth2} />
          <path d={`M${120 + hip - 3} 262l2 82-4 58h-18l-2-58-4-78z`} fill={shade(cloth2, -0.15)} />
          <path d={`M${120 - hip + 2} 396h24l2 22h-30z`} fill={boot} />
          <path d={`M${120 + hip - 2} 396h-24l-2 22h30z`} fill={boot} />
          {/* arms */}
          <path d={`M${120 - sh + 2} 128c-10 10-14 50-16 76l-4 56c0 6 8 8 10 2l8-58c4-24 10-46 14-60z`} fill={`url(#${g('skin')})`} />
          <path d={`M${120 + sh - 2} 128c10 10 14 50 16 76l4 56c0 6-8 8-10 2l-8-58c-4-24-10-46-14-60z`} fill={`url(#${g('skin')})`} />
          <path d={`M${120 - sh + 2} 128c-8 8-12 30-14 48h16c2-14 6-30 10-42z`} fill={`url(#${g('cloth')})`} />
          <path d={`M${120 + sh - 2} 128c8 8 12 30 14 48h-16c-2-14-6-30-10-42z`} fill={`url(#${g('cloth')})`} />
          {/* neck and tunic */}
          <path d="M111 98h18v26h-18z" fill={shade(skin, -0.18)} />
          <path d={`M${120 - sh} 126c8-8 20-8 26-10l14 14 14-14c6 2 18 2 26 10l-6 70c-2 ${female ? 10 : 6} ${female ? -4 : -2} 14 ${-(sh - waist) + 6} 22 l${(hip - waist) - 4} 50h-${hip * 2 - 4}l${(hip - waist) - 4}-50c${-(sh - waist) + 2}-8-${female ? 6 : 4}-12-${female ? 8 : 6}-22z`} fill={`url(#${g('cloth')})`} />
          <path d={`M${120 - hip + 2} 248h${hip * 2 - 4}v10h-${hip * 2 - 4}z`} fill={shade(cloth2, -0.25)} />
          {!back && <path d="M110 118l10 12 10-12" fill="none" stroke={shade(cloth, -0.4)} strokeWidth="1.5" />}
          {/* head */}
          <ellipse cx="96" cy="78" rx="4" ry="7" fill={shade(skin, -0.12)} />
          <ellipse cx="144" cy="78" rx="4" ry="7" fill={shade(skin, -0.12)} />
          <path d={`M120 44c-15 0-24 12-24 30 0 ${female ? 18 : 16} 10 32 24 32s24-14 24-32c0-18-9-30-24-30z`} fill={`url(#${g('skin')})`} />
          {!back && (
            <g className="ke-lv-face">
              <path d="M106 71q5-3 10 0" fill="none" stroke={brows} strokeWidth={female ? 1.8 : 2.6} strokeLinecap="round" />
              <path d="M124 71q5-3 10 0" fill="none" stroke={brows} strokeWidth={female ? 1.8 : 2.6} strokeLinecap="round" />
              <ellipse cx="111" cy="78" rx="4.2" ry="2.6" fill="#f4ece4" />
              <ellipse cx="129" cy="78" rx="4.2" ry="2.6" fill="#f4ece4" />
              <circle cx="111" cy="78" r="2.2" fill={eyes} />
              <circle cx="129" cy="78" r="2.2" fill={eyes} />
              <circle cx="111" cy="78" r=".9" fill="#120c0a" />
              <circle cx="129" cy="78" r=".9" fill="#120c0a" />
              <path d="M120 80v8l-2.5 2" fill="none" stroke={shade(skin, -0.3)} strokeWidth="1.2" strokeLinecap="round" />
              <path d="M114 96q6 3 12 0" fill="none" stroke={shade(skin, -0.38)} strokeWidth="1.4" strokeLinecap="round" />
            </g>
          )}
          {/* beard */}
          {!back && bf === 'full' && <path d="M98 84c0 18 10 30 22 30s22-12 22-30c-4 6-8 8-12 8-3-4-7-5-10-5s-7 1-10 5c-4 0-8-2-12-8z" fill={beard} />}
          {!back && bf === 'chin' && <path d="M110 96c2 8 6 16 10 16s8-8 10-16c-3 2-6 2-10 2s-7 0-10-2z" fill={beard} />}
          {!back && (bf === 'moustache' || bf === 'full') && <path d="M110 92c4-3 7-3 10-1 3-2 6-2 10 1-3 2-6 3-10 2-4 1-7 0-10-2z" fill={shade(beard, -0.1)} />}
          {!back && bf === 'stubble' && <path d="M98 84c0 18 10 30 22 30s22-12 22-30c-4 6-8 8-12 8-3-4-7-5-10-5s-7 1-10 5c-4 0-8-2-12-8z" fill={beard} opacity=".38" />}
          {/* hair on the head */}
          {hf !== 'none' && hf !== 'mohawk' && <path d={back ? 'M95 76c-2-22 8-36 25-36s27 14 25 36c-6 12-6 26-6 30h-38c0-4 0-18-6-30z' : 'M95 74c-2-20 9-34 25-34s27 14 25 34c-4-10-12-18-25-18-10 0-18 4-22 10-1 2-2 5-3 8z'} fill={`url(#${g('hair')})`} />}
          {hf === 'mohawk' && <path d="M112 42c2-6 14-6 16 0l2 30h-20z" fill={`url(#${g('hair')})`} />}
          {hf === 'tied' && !back && <ellipse cx="120" cy="38" rx="9" ry="7" fill={`url(#${g('hair')})`} />}
          {hf === 'long' && !back && <path d="M95 74c-2 12-2 30 2 40h8c-4-12-4-26-2-36zM145 74c2 12 2 30-2 40h-8c4-12 4-26 2-36z" fill={`url(#${g('hair')})`} />}
      </>
    </g>
  );
}

/** The stand-in: a stage and the figure at its size (the look editor's size tab sets it beside the game's). */
function StandIn({ scene, uid }) {
  const base = CAMERAS[scene.view] ?? CAMERAS.body;
  // a taller or shorter body: the head views follow the head; the body view zooms out to keep a tall body whole
  const h = drawnHeight(scene.shape?.height);
  const cam = scene.view === 'body' || !CAMERAS[scene.view]
    ? { x: 120, y: h > 1 ? 420 - 198 * h : base.y, s: base.s / Math.max(1, h) }
    : { x: base.x, y: 420 - (420 - base.y) * h, s: base.s };
  return (
    <svg className="ke-lv-svg" viewBox="0 0 240 440" preserveAspectRatio="xMidYMid meet" aria-hidden="true" focusable="false">
      <defs>
        <radialGradient id={`${uid}-floor`} cx=".5" cy=".5" r=".5">
          <stop offset="0" stopColor="#ff8a3d" stopOpacity=".42" /><stop offset=".55" stopColor="#c2410c" stopOpacity=".16" /><stop offset="1" stopColor="#000" stopOpacity="0" />
        </radialGradient>
      </defs>
      <g className="ke-lv-cam" style={{ transform: `translate(120px, 220px) scale(${cam.s}) translate(${-cam.x}px, ${-cam.y}px)` }}>
        <ellipse cx="120" cy="420" rx="86" ry="14" fill={`url(#${uid}-floor)`} />
        <Figure look={scene.look} colors={scene.colors} styles={scene.styles} shape={scene.shape} yaw={scene.yaw} id={uid} />
      </g>
    </svg>
  );
}

// the small figures of the pickers (a preset without its picture, the body type cards, the sizes): the stand-in's
// figure framed by a viewBox
const ICON_BOXES = { body: '16 22 208 406', head: '80 28 80 90', tall: '10 -80 220 506' };

/** A small figure for a tile: `view` 'body', 'head' or 'tall' (room for a body up to 1.3 times as tall); `ghost` draws
 *  only its dashed outline. */
export function FigureIcon({ look, colors = null, styles = null, shape = null, view = 'body', ghost = false }) {
  const uid = React.useId().replace(/:/g, '');
  return (
    <svg className={'ke-lv-icon' + (ghost ? ' ke-lv-ghost' : '')} viewBox={ICON_BOXES[view] ?? ICON_BOXES.body}
      preserveAspectRatio="xMidYMax meet" aria-hidden="true" focusable="false">
      <Figure look={look} colors={colors} styles={styles} shape={shape} id={uid} />
    </svg>
  );
}

const reducedMotion = () => typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

// a renderer without a status store always mounts
const ALWAYS = Object.freeze({ state: 'ready', draw: true, line: null, action: null, progress: null });
const noSub = () => () => {};
const always = () => ALWAYS;
/** The renderer's status (the header's `status`), or ALWAYS. */
const useStatus = (r) => React.useSyncExternalStore(r?.status?.subscribe ?? noSub, r?.status?.get ?? always);

/** A registered renderer's element and instance: mount, update, resize, active and dispose as the header says. */
function RendererHost({ r, scene, compact, onFail, onReady, onWaiting, onReport }) {
  const host = React.useRef(null);
  const inst = React.useRef(null);
  const latest = React.useRef(scene);
  latest.current = scene;
  React.useEffect(() => {
    const el = host.current;
    let live = true;
    const fail = (e) => { if (live) { live = false; onFail(e); } };
    const ctx = {
      compact, reducedMotion: reducedMotion(), fail,
      ready: () => { if (live) onReady(); },
      waiting: () => { if (live) onWaiting(); },
      report: (list) => { if (live) onReport(Array.isArray(list) ? list : []); },
    };
    try { inst.current = r.mount(el, latest.current, ctx) ?? null; } catch (e) { fail(e); return undefined; }
    const call = (k, ...a) => { if (!live) return; try { inst.current?.[k]?.(...a); } catch (e) { fail(e); } };
    const size = () => call('resize', el.clientWidth, el.clientHeight, window.devicePixelRatio || 1);
    size();
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(size) : null;
    ro?.observe(el);
    let seen = true;
    const shown = () => call('active', seen && document.visibilityState !== 'hidden');
    const io = typeof IntersectionObserver === 'function'
      ? new IntersectionObserver((es) => { seen = es.some((x) => x.isIntersecting); shown(); }) : null;
    io?.observe(el);
    document.addEventListener('visibilitychange', shown);
    window.addEventListener('resize', size);
    return () => {
      live = false;
      ro?.disconnect();
      io?.disconnect();
      document.removeEventListener('visibilitychange', shown);
      window.removeEventListener('resize', size);
      try { inst.current?.dispose?.(); } catch { /* the renderer's own cleanup */ }
      inst.current = null;
    };
    // a new renderer, or a compact view becoming a full one, mounts again; scene changes go to update()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [r, compact]);
  React.useEffect(() => { try { inst.current?.update?.(scene); } catch (e) { onFail(e); } }, [scene, onFail]);
  return <div ref={host} className="ke-lv-host" />;
}

const ICONS = {
  body: <path d="M12 3.2a2.2 2.2 0 1 1 0 4.4 2.2 2.2 0 0 1 0-4.4zM8.5 9h7l-1 6.2h-1.2l-.5 5.6h-3.6l-.5-5.6H7.5z" />,
  head: <path d="M12 3.5c3 0 5 2.2 5 5.4 0 3.3-2.2 6.1-5 6.1s-5-2.8-5-6.1c0-3.2 2-5.4 5-5.4zM5.5 21c.6-3.3 3.1-5 6.5-5s5.9 1.7 6.5 5z" />,
  eyes: <path d="M2.5 12S6 6.5 12 6.5 21.5 12 21.5 12 18 17.5 12 17.5 2.5 12 2.5 12zm9.5-3a3 3 0 1 0 0 6 3 3 0 0 0 0-6z" fillRule="evenodd" />,
};

/** The stage's one short sentence about the 3D view (no art yet, the game running ...) with its button and progress. */
function Notice({ notice, compact, act, deckId }) {
  const { line, action, progress } = notice;
  const label = action ? t(`editor.look.preview.actions.${action}`) : null;
  return (
    <div className={'ke-lv-note' + (compact ? ' compact' : '')} role="status" data-testid="look-viewport-note" data-line={line}>
      <span className="ke-lv-note-line">{t(line)}</span>
      {!compact && progress != null && (
        <span className="ke-lv-note-bar" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(progress * 100)}>
          <span style={{ width: `${Math.round(progress * 100)}%` }} />
        </span>
      )}
      {!compact && action && (
        <button type="button" className="button ghost ke-lv-note-act" data-action={action} data-deck-id={`${deckId}-note`} data-deck-a={label}
          onClick={() => act(action)}>{label}</button>
      )}
    </div>
  );
}

const NO_MODS = Object.freeze({});
const degrees = (yaw) => Math.round((yaw * 180) / Math.PI);

/** `value` (plain data), kept as the same object while its content stays the same: the editors build their looks again on
 *  every render, and the renderer (its update) and the resolved model should only work again when the look changes. */
function useSteady(value) {
  const key = JSON.stringify(value);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  return React.useMemo(() => value, [key]);
}

/** The character art and the mods' looks, loaded once the first time a renderer draws (never for the stand-in). */
function useLookData(want) {
  const d = React.useSyncExternalStore(subscribeLookData, lookData);
  React.useEffect(() => { if (want && d.state === 'idle') loadLookData(ASSET_BASE); }, [want, d.state]);
  return d;
}

/**
 * The viewport. Props: `look`, `base`, `mods`, `colors`, `styles`, `parts`, `places`, `shape` (the scene, above), `view`,
 * `onView(view)`; `yaw` and `onYaw(yaw)` (uncontrolled when `yaw` is left out); `compact` (a small view: no buttons, no
 * turning); `label`; `onRenderer(name | 'placeholder')`.
 */
export function LookViewport({ look, base = null, mods = NO_MODS, colors, styles = null, parts = null, places = null, shape = null, view = 'body', onView, yaw: yawProp, onYaw, onRenderer, compact = false, label, deckId = 'look-view' }) {
  useLanguage();
  const uid = React.useId().replace(/:/g, '');
  const r = useRenderer();
  const [failed, setFailed] = React.useState(null);
  const [ready, setReady] = React.useState(null);
  const [ownYaw, setOwnYaw] = React.useState(0);
  const yaw = yawProp ?? ownYaw;
  const setYaw = (v) => { const n = Math.atan2(Math.sin(v), Math.cos(v)); if (yawProp == null) setOwnYaw(n); onYaw?.(n); };
  const drag = React.useRef(null);
  const status = useStatus(r);
  const [reports, setReports] = React.useState(null);
  // a failure holds for its renderer while the status and the loaded art stay the same (the game closing, new art or
  // mods: mount again). The art matters on its own: when an extraction ends, its task leaves the feed before the new
  // status comes, so the view may fail once more over the old art with the status already "ready"
  const artSeen = React.useSyncExternalStore(subscribeLookData, lookData);
  const broke = failed && failed.r === r && failed.state === status.state && failed.art === artSeen ? failed : null;
  const live = r && !broke && status.draw ? r : null;
  React.useEffect(() => { onRenderer?.(live ? live.name : 'placeholder'); }, [live, onRenderer]);
  const data = useLookData(!!live);
  const steady = useSteady({ look, base: base ?? look, mods, colors, styles, parts, places, shape });
  // what the renderer draws (look-parts.js): only while one draws, again only when the look's content or the data change
  const model = React.useMemo(() => (live && data.index
    ? resolveModel({ look: steady.look, base: steady.base, mods: steady.mods, parts: steady.parts, places: steady.places, shape: steady.shape }, data.index, data.mods)
    : null), [live, data, steady]);
  const modelState = data.state === 'ready' ? 'ready' : data.state === 'none' ? 'none' : 'loading';
  const scene = React.useMemo(() => ({ ...steady, view, yaw, model, modelState }), [steady, view, yaw, model, modelState]);
  const stateNow = React.useRef(status.state);
  stateNow.current = status.state;
  const artNow = React.useRef(artSeen);
  artNow.current = artSeen;
  const [waiting, setWaiting] = React.useState(null);
  const fail = React.useCallback((e) => {
    // eslint-disable-next-line no-console
    console.warn(`Character preview "${r?.name}" failed; showing the drawn figure.`, e);
    setFailed({ r, state: stateNow.current, art: artNow.current, error: e });
    setReady(null);
    setWaiting(null);
    setReports(null);
  }, [r]);
  const onReady = React.useCallback(() => { setReady(r); setWaiting(null); }, [r]);
  const onWaiting = React.useCallback(() => { setReady(null); setWaiting(r); }, [r]);
  const onReport = React.useCallback((list) => setReports(list), []);
  React.useEffect(() => { if (!live) { setReady(null); setWaiting(null); setReports(null); } }, [live]);
  const shown = !!live && ready === live;
  // the one sentence: the status's (no art, the game running ...), else the failure's, else a mod look the view can't draw
  const notice = status.line ? { line: status.line, action: status.action, progress: status.progress }
    : broke ? { line: failLine(broke.error), action: failAction(broke.error) }
      : shown && modFallback(model, reports ?? []) ? { line: 'editor.look.preview.modPart', action: null }
        : live && waiting === live ? { line: 'editor.look.preview.restoring', action: null }
          : null;
  const act = (a) => (a === 'again' ? setFailed(null) : r?.status?.act?.(a));
  const down = (e) => {
    if (compact || e.button !== 0) return;
    drag.current = { x: e.clientX, yaw };
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const move = (e) => { if (drag.current) setYaw(drag.current.yaw + (e.clientX - drag.current.x) / 90); };
  const up = () => { drag.current = null; };
  const key = (e) => {
    if (compact) return;
    if (e.key === 'ArrowLeft' || e.key === 'ArrowRight') { e.preventDefault(); setYaw(yaw + (e.key === 'ArrowLeft' ? -0.35 : 0.35)); }
    if (e.key === 'Home') { e.preventDefault(); setYaw(0); }
  };
  // the stage turns the character (a slider of its turn, in degrees); a compact one is only a picture
  const turn = compact ? { role: 'img' } : {
    role: 'slider', tabIndex: 0, 'aria-orientation': 'horizontal', 'aria-valuemin': -180, 'aria-valuemax': 180,
    'aria-valuenow': degrees(yaw), 'aria-valuetext': `${degrees(yaw)}°`, 'data-deck-id': deckId, 'data-deck-a': t('editor.look.turn'),
  };
  return (
    <div className={'ke-lv' + (compact ? ' compact' : '')} data-view={view} data-renderer={live ? live.name : 'placeholder'} data-preview={status.state} data-testid="look-viewport">
      <div className="ke-lv-stage" aria-label={label ?? t('editor.look.viewport')} {...turn}
        onPointerDown={down} onPointerMove={move} onPointerUp={up} onPointerCancel={up} onKeyDown={key}
        onClick={compact ? undefined : (e) => { if (e.detail === 0) setYaw(yaw + Math.PI / 4); }}>
        {!shown && <StandIn scene={scene} uid={uid} />}
        {live && <RendererHost r={live} scene={scene} compact={compact} onFail={fail} onReady={onReady} onWaiting={onWaiting} onReport={onReport} />}
      </div>
      {notice && <Notice notice={notice} compact={compact} act={act} deckId={deckId} />}
      {!compact && (
        <div className="ke-lv-bar">
          <div className="ke-lv-views" role="radiogroup" aria-label={t('editor.look.camera')}>
            {VIEWS.map((v) => (
              <button key={v} type="button" role="radio" aria-checked={view === v} className={'ke-lv-view' + (view === v ? ' on' : '')}
                title={t(`editor.look.views.${v}`)} aria-label={t(`editor.look.views.${v}`)} data-deck-id={`${deckId}-${v}`}
                data-deck-a={t(`editor.look.views.${v}`)} onClick={() => onView?.(v)}>
                <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false">{ICONS[v]}</svg>
              </button>
            ))}
          </div>
          <span className="ke-lv-turn" aria-hidden="true">
            <svg viewBox="0 0 24 24" focusable="false"><path d="M4 12a8 8 0 0 1 14-5.3M20 12a8 8 0 0 1-14 5.3" /><path d="M18.5 3v4h-4M5.5 21v-4h4" /></svg>
            {t('editor.look.dragToTurn')}
          </span>
        </div>
      )}
    </div>
  );
}
