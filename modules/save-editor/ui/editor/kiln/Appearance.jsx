import { ArtImage, fetchArtwork, useArtworkGeneration } from '../native-art.jsx';
// SPDX-License-Identifier: MIT
// Appearance: a character's look laid out as the game's own character creator. A large view of the character
// (LookViewport.jsx: the 3D character view of components/CharacterPreview.tsx where the launcher has the character art
// and WebGL, else a stand-in figure with one line saying why) and beside it the creator's
// tabs in its order (body type with the presets, skin, hair, hair colour, beard, beard colour, eyes, eyebrows, voice) and
// Kiln's own (body size, body parts, mod looks). Every choice is a picture (owner rule: visual pickers, no text inputs,
// no number lists): the creator's preset, hairstyle and beard pictures and voice clips (Game art looks/: look-art.js,
// with a drawn figure while there is none), the creator's colour swatches.
// `LookEditor` is shared by the save editor's Appearance tab (default export) and the server character profile editor
// (`ProfileLook`, pages/servers/characters/ProfileEditor.tsx); the Deck draws the same (every tile and tab is a focus
// stop: data-deck-id). The lists are the game's (looks.js, data/character-looks.json); a pick only ever writes an id the
// game's own lists have (owner pick D1: a game without a mod must still draw the body). In the save editor Kiln's look
// layer (a mod's look the game's bytes cannot hold, carried in kiln/data/characters/<id>.json) is shown with its mod's
// name and icon. Kiln's tabs put mod looks on (mod-looks.js: the enabled mods' races, colours, hairstyles and beards, as
// Kiln's Appearance.Set does: the bytes keep a game look under each), body parts (a mod's, the game's, or none) and a
// body size; each comes off by its own Take off. Picking a game look for a field the layer sets takes that field out of
// the layer, as Kiln does; a game preset sets the game's look beneath and keeps the mod looks.
import React from 'react';
import { Banner, Button } from '../../ui';
import { currentLocale, t, useLanguage } from '../../i18n';
import { tex } from '../src/ui.js';
import { ASSET_BASE } from '../src/platform.js';
import { items as gameItems } from '../src/gamedata.js';
import { gridKey, useEditorEnv } from './env.jsx';
import { readOnly, useSession } from './session.js';
import { COLOR_FIELDS, PROFILE_FIELDS, gameKnows, gameParts, lookCatalog, lookLabel, profileName, resolveProfileName, setLookBuild, styleName,
  swatch, viewOf, voiceBody, withPreset, hexId } from './looks.js';
import { ID_FIELDS, clearLayer, decodeLook, layerEmpty, layerFields, layerParts, layerPlaces, overLook, shapeOf, withPart, withPlace, withShape } from '../shared/character-look.mjs';
import { MIN_KILN, modGroups, pendingMods, pickModField, pickRace, placeGroups, presetLook, runtimeReads, showsModLooks, useModLooks } from './mod-looks.js';
import { gameName } from './game-names.js';
import { lookArt } from './look-art.js';
import { lookDataUrl } from './look-parts.js';
import { FigureIcon, LookViewport } from './LookViewport.jsx';
import { useGame, useGameStatus, useLibrary } from '../../api/hooks';
import { useCharacterPreview } from '../../components/CharacterPreview';
import { currentBuild } from '../../shell/gameBuild';
const useNavigate = () => () => window.dispatchEvent(new Event('shroudforge-open-runtime-settings'));
import { EMBLEMS, ModIcon, iconRef } from '../../shell/modIcons';

const two = (n) => String(n).padStart(2, '0');
// the game's own text for a style item, when the extracted names have one
const gameItem = (itemId) => gameName('items', String(itemId), currentLocale());
/** "character-looks" -> "Character looks", "emberSkin" -> "Ember skin": a name made readable when nothing names it. */
export function readable(s) {
  const w = String(s ?? '').replace(/[-_.]+/g, ' ').replace(/([a-z])([A-Z])/g, '$1 $2').trim().toLowerCase();
  return w.charAt(0).toUpperCase() + w.slice(1);
}

/** The creator's tabs in its order, then Kiln's: the game's icon for it (ui/<name>.webp) and the fields it picks. */
export const TABS = [
  { id: 'body', title: 'editor.look.body', icon: 'bodytype', fields: ['body', 'preset'] },
  { id: 'skin', title: 'editor.look.skin', icon: 'SkinColor', fields: ['skin'] },
  { id: 'hair', title: 'editor.look.hair', icon: 'hair', fields: ['hair'] },
  { id: 'hairColor', title: 'editor.look.hairColor', icon: 'haircolor', fields: ['hairColor'] },
  { id: 'beard', title: 'editor.look.beard', icon: 'beard', fields: ['beard'] },
  { id: 'beardColor', title: 'editor.look.beardColor', icon: 'beardcolor', fields: ['beardColor'] },
  { id: 'eyes', title: 'editor.look.eyes', icon: 'eyeColor', fields: ['eyes'] },
  { id: 'eyeBrows', title: 'editor.look.eyeBrows', icon: 'eyeBrowColor', fields: ['eyeBrows'] },
  { id: 'voice', title: 'editor.look.voice', icon: 'voice', fields: ['voice'] },
  { id: 'shape', title: 'editor.look.tabs.shape', kiln: true, fields: [] },
  { id: 'parts', title: 'editor.look.tabs.parts', kiln: true, fields: [] },
  { id: 'mods', title: 'editor.look.layerTitle', kiln: true, fields: [] },
];

// ---- small pictures ----

const DROP = <path d="M19.2 13.2c1.5 1.8 2.4 3.1 2.4 4.3a2.4 2.4 0 0 1-4.8 0c0-1.2.9-2.5 2.4-4.3z" />;
const HAIR = <path d="M4.5 13c0-5.2 3.1-9 7.5-9s7.5 3.8 7.5 9c0 3-1 6-2 8h-2c1-2 1.5-5 1.5-7.5 0-3.6-2-5.6-5-5.6s-5 2-5 5.6c0 2.5.5 5.5 1.5 7.5h-2c-1-2-2-5-2-8z" />;
const BEARD = <path d="M5.5 7.5c0 7.5 2.8 13 6.5 13s6.5-5.5 6.5-13c-1.6 2.2-3.2 3.2-4.8 3.2-.5-1-1.1-1.5-1.7-1.5s-1.2.5-1.7 1.5c-1.6 0-3.2-1-4.8-3.2z" />;
const EYE = <path fillRule="evenodd" d="M2.5 13S6 7.5 12 7.5 21.5 13 21.5 13 18 18.5 12 18.5 2.5 13 2.5 13zm9.5-3a3 3 0 1 0 0 6 3 3 0 0 0 0-6z" />;
/** The tab pictures drawn here, for a tab the game has no icon for (Kiln's) or while there is no Game art. */
const GLYPHS = {
  body: <path d="M12 2.6a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5zM7.6 9h8.8l-1.3 6.6h-1.5l-.5 5.8h-2.2l-.5-5.8H8.9z" />,
  skin: <><circle cx="12" cy="12" r="8.5" opacity=".35" /><path d="M12 3.5a8.5 8.5 0 0 1 0 17z" /></>,
  hair: HAIR,
  hairColor: <><g transform="translate(-2 0) scale(.9)">{HAIR}</g>{DROP}</>,
  beard: BEARD,
  beardColor: <><g transform="translate(-2 0) scale(.9)">{BEARD}</g>{DROP}</>,
  eyes: EYE,
  eyeBrows: <><path d="M3.5 9.6C6.6 6.3 9.6 5.7 12 5.7s5.4.6 8.5 3.9l-1.2 1.2C16.6 8.2 14.2 7.7 12 7.7s-4.6.5-7.3 3.1z" /><g transform="translate(2.4 4.2) scale(.8)">{EYE}</g></>,
  voice: <path d="M3 10h2.2v4H3zM7.2 7h2.2v10H7.2zM11.4 3.5h2.2v17h-2.2zM15.6 7.5h2.2v9h-2.2zM19.8 10h2.2v4h-2.2z" />,
  shape: <path d="M9 2.8a2.3 2.3 0 1 1 0 4.6 2.3 2.3 0 0 1 0-4.6zM5 8.8h8l-1.2 6h-1.3l-.5 6.4H8l-.5-6.4H6.2zM18.5 3l3 3.4h-2v11.2h2l-3 3.4-3-3.4h2V6.4h-2z" />,
  parts: <path d="M10 3.5a2 2 0 0 1 4 0V5h4.5v4.5H20a2 2 0 0 1 0 4h-1.5V19H14v-1.5a2 2 0 0 0-4 0V19H5.5v-5.5H7a2 2 0 0 0 0-4H5.5V5H10z" />,
  mods: <path d="M12 2.5c.8 3.4 3.3 4.6 3.3 7.8 0 .9-.3 1.7-.7 2.3 1.4-.4 2.4-1.7 2.6-3.2 1.5 1.6 2.3 3.6 2.3 5.6 0 4.1-3.4 6.5-7.5 6.5S4.5 19.1 4.5 15c0-3.7 2.6-5.6 4-8.3.4 1.5 1.2 2.6 2.4 3.2-.5-2.6.2-5.3 1.1-7.4z" />,
};

function Glyph({ id }) {
  return <svg className="ke-glyph" viewBox="0 0 24 24" aria-hidden="true" focusable="false">{GLYPHS[id]}</svg>;
}

/** A tab's picture: the game's own icon once the Game art has it, else the drawn one. */
function TabIcon({ tab }) {
  const [bad, setBad] = React.useState(false);
  if (tab.icon && !bad) return <ArtImage className="ke-le-gi" src={tex(tab.icon)} alt="" aria-hidden="true" draggable={false} data-fallback="" onError={() => setBad(true)} />;
  return <Glyph id={tab.id} />;
}

/** A creator picture with its own stand-in (no Game art yet, or art made before the creator's pictures were). */
function Art({ src, children }) {
  const [bad, setBad] = React.useState(null);
  if (bad === src) return children;
  return <ArtImage className="ke-lt-art" src={src} alt="" aria-hidden="true" draggable={false} data-fallback="" onError={() => setBad(src)} />;
}

function Lock() {
  return <svg className="ke-lt-lock" viewBox="0 0 16 16" aria-hidden="true"><rect x="3" y="7" width="10" height="7" rx="1.5" /><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" /></svg>;
}

function Keep() {
  return <svg className="ke-lt-keep" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12a7 7 0 0 1 12-4.9M19 12a7 7 0 0 1-12 4.9" /><path d="M17.5 3.5v4h-4M6.5 20.5v-4h4" /></svg>;
}

/** A voice's tile picture: a sound wave of its own (from its id), so the ten tiles differ at a glance. */
function Wave({ value }) {
  const bars = Array.from({ length: 9 }, (_, i) => 0.22 + (((value >>> (i * 3)) & 7) / 7) * 0.78 * Math.sin(((i + 1) / 10) * Math.PI));
  return (
    <svg className="ke-lt-wave" viewBox="0 0 38 24" aria-hidden="true" focusable="false">
      {bars.map((b, i) => <rect key={i} x={1.5 + i * 4} y={12 - b * 10} width="2.6" height={Math.max(2.6, b * 20)} rx="1.3" />)}
    </svg>
  );
}

/** Female or male, as the creator's body type icons draw it. */
function BodyMark({ body }) {
  if (body !== 0 && body !== 1) return null;
  return (
    <svg className="ke-lt-sex" viewBox="0 0 16 16" aria-hidden="true" focusable="false">
      {body === 0 ? <><circle cx="8" cy="6" r="3.6" /><path d="M8 9.6v5M5.6 12.6h4.8" /></>
        : <><circle cx="6.6" cy="9.4" r="3.6" /><path d="M9.2 6.8l4-4M9.8 2.6h3.6v3.6" /></>}
    </svg>
  );
}

// the body parts' places on a small figure (BodyPartSlot); hair, eyebrows and beard are the head's
const SLOT_AT = { head: 'head', hair: 'head', eyebrow: 'head', beard: 'head', neck: 'neck', collar: 'collar', chest: 'chest',
  waist: 'waist', crotch: 'crotch', upperarms: 'upperArms', lowerarms: 'lowerArms', hands: 'hands', upperlegs: 'upperLegs',
  lowerlegs: 'lowerLegs', feet: 'feet' };
const PIECES = [
  ['head', <circle key="h" cx="20" cy="8" r="6" />], ['neck', <rect key="n" x="18" y="14" width="4" height="3" />],
  ['collar', <rect key="c" x="12" y="17" width="16" height="3" rx="1.5" />], ['chest', <rect key="ch" x="13" y="20.5" width="14" height="7.5" />],
  ['waist', <rect key="w" x="14" y="28.5" width="12" height="5.5" />], ['crotch', <rect key="cr" x="13" y="34.5" width="14" height="5" />],
  ['upperArms', <path key="ua" d="M7 18h5v10H7zM28 18h5v10h-5z" />], ['lowerArms', <path key="la" d="M6.5 28.5h5v8.5h-5zM28.5 28.5h5v8.5h-5z" />],
  ['hands', <path key="ha" d="M6 37.5h5.5v4H6zM28.5 37.5H34v4h-5.5z" />], ['upperLegs', <path key="ul" d="M13.5 40h6v11.5h-6zM20.5 40h6v11.5h-6z" />],
  ['lowerLegs', <path key="ll" d="M14 52h5.5v11h-5.5zM20.5 52H26v11h-5.5z" />], ['feet', <path key="f" d="M13 63.5h7V67h-7zM20 63.5h7V67h-7z" />],
];
function SlotFigure({ slot }) {
  const at = SLOT_AT[String(slot).toLowerCase()];
  return (
    <svg className="ke-slotfig" viewBox="0 0 40 70" aria-hidden="true" focusable="false">
      {PIECES.map(([k, el]) => React.cloneElement(el, { className: k === at ? 'on' : undefined }))}
    </svg>
  );
}

// ---- the scene a look draws ----

/** A hairstyle's or beard's name as the viewport draws it (LookViewport.jsx `styles`): Kiln's English name ("Pony Bun",
 *  the same in every language), a mod item's English name when the mod overlay has it, else 'mod'; null for none. */
export function drawnStyle(catalog, field, v) {
  if (v == null || v === 0) return null;
  const e = catalog.entry(field, v);
  if (e) return e.name?.replace(/^(Hair|Beard): /, '') || null;
  const it = gameItems[String(v >>> 0)];
  return it?.modded && it.en ? it.en : 'mod';
}

/** The colours and style names the viewport and the figures draw a look with. */
export function sceneOf(catalog, look) {
  return {
    colors: { skin: swatch(catalog, 'skin', look?.skin), hair: swatch(catalog, 'hairColor', look?.hairColor), beard: swatch(catalog, 'beardColor', look?.beardColor),
      eyeBrows: swatch(catalog, 'eyeBrows', look?.eyeBrows), eyes: swatch(catalog, 'eyes', look?.eyes) },
    styles: { hair: drawnStyle(catalog, 'hair', look?.hair), beard: drawnStyle(catalog, 'beard', look?.beard) },
  };
}

/** sceneOf with a mod's colours too (their own colour, from looks.json). */
export function sceneWith(catalog, look, mods) {
  const sw = (f, v) => swatch(catalog, f, v) ?? mods?.colors.get(v >>> 0)?.hex ?? null;
  return {
    colors: { skin: sw('skin', look?.skin), hair: sw('hairColor', look?.hairColor), beard: sw('beardColor', look?.beardColor),
      eyeBrows: sw('eyeBrows', look?.eyeBrows), eyes: sw('eyes', look?.eyes) },
    styles: { hair: drawnStyle(catalog, 'hair', look?.hair), beard: drawnStyle(catalog, 'beard', look?.beard) },
  };
}

// ---- the tiles ----

/** The choices of one field, in the creator's order (only the creator's presets; the current value first when no list
 *  has it, so it shows). */
function choicesOf(catalog, field, value, filter) {
  let list;
  if (field === 'body') list = [{ id: 0 }, { id: 1 }];
  else if (field === 'preset') list = catalog.creatorPresets;
  else list = catalog.listOf(field);
  if (filter) list = list.filter((e) => filter(field, e));
  if (value != null && !list.some((e) => e.id === value)) list = [{ id: value, foreign: true }, ...list];
  return list;
}

const kindOf = (field) => (COLOR_FIELDS.includes(field) ? 'swatch' : field === 'preset' ? 'portrait' : field === 'body' ? 'figure' : field === 'voice' ? 'voice' : 'style');

/** One choice: its picture, chosen (`on`) or what a profile leaves as it is (`ghost`, a dashed edge). */
function Choice({ catalog, field, entry, on, ghost, disabled, deckId, onPick, scene }) {
  const kind = kindOf(field);
  const name = lookLabel(t, catalog, field, entry.id, gameItem);
  const title = [name, entry.locked && t('editor.look.locked'), entry.foreign && t('editor.look.foreign')].filter(Boolean).join(' · ');
  const cls = ['ke-lt', kind, on && 'on', ghost && 'ghost', entry.foreign && 'foreign'].filter(Boolean).join(' ');
  let pic;
  if (kind === 'swatch') {
    pic = <span className="ke-lt-sw" aria-hidden="true" />;
  } else if (kind === 'figure') {
    pic = <><span className="ke-lt-pic"><FigureIcon look={{ body: entry.id }} colors={scene.colors} styles={scene.styles} /></span>
      <span className="ke-lt-word">{name}</span></>;
  } else if (kind === 'portrait') {
    const p = catalog.entry('preset', entry.id);
    const own = p ? sceneOf(catalog, p) : null;
    pic = <><span className="ke-lt-pic">
      {p?.n ? <Art src={lookArt('preset', entry.id)}><FigureIcon look={{ body: p.body }} colors={own.colors} styles={own.styles} /></Art>
        : <FigureIcon look={{ body: p?.body }} colors={own?.colors} styles={own?.styles} ghost={!p} />}
    </span><span className="ke-lt-n">{p?.n ? two(p.n) : '?'}</span></>;
  } else if (kind === 'voice') {
    const e = catalog.entry('voice', entry.id);
    pic = <><Wave value={entry.id} /><span className="ke-lt-foot"><span className="ke-lt-n">{e?.n ? two(e.n) : '?'}</span><BodyMark body={voiceBody(catalog, entry.id)} /></span></>;
  } else {
    // a hairstyle or a beard: the creator's picture, else the figure's head wearing it (a beard on the male body)
    const style = drawnStyle(catalog, field, entry.id);
    const head = <FigureIcon view="head" look={{ body: field === 'beard' ? 1 : scene.body }} colors={scene.colors}
      styles={{ hair: field === 'hair' ? style : scene.styles.hair, beard: field === 'beard' ? style : null }} />;
    pic = <span className="ke-lt-pic">{entry.foreign || (field === 'hair' && entry.id === 0) ? head : <Art src={lookArt(field, entry.id)}>{head}</Art>}</span>;
  }
  return (
    <button type="button" className={cls} aria-pressed={!!on} aria-label={title} title={title} data-editor-cell={entry.foreign ? undefined : ''}
      data-deck-id={deckId} disabled={disabled || entry.foreign} onKeyDown={gridKey} onClick={() => onPick(entry.id)}
      style={kind === 'swatch' ? { '--sw': swatch(catalog, field, entry.id) ?? 'transparent' } : undefined}>
      {pic}
      {entry.locked && <Lock />}
    </button>
  );
}

/** The tiles of one field. `keep` (a profile): the first tile leaves the field as it is. */
function FieldGrid({ field, ctx, labelledBy }) {
  const { catalog, look, keep, keepWord, base, filter, onPick, disabled, id, scene } = ctx;
  const value = look?.[field];
  const kept = !!keep?.[field];
  const shown = kept ? base?.[field] : value;
  const choices = choicesOf(catalog, field, shown ?? null, filter);
  const word = typeof keepWord === 'function' ? keepWord(field) : keepWord;
  const kind = kindOf(field);
  return (
    <div className={'ke-lg ' + kind} data-look-field={field} data-editor-grid="" role="group" aria-labelledby={labelledBy}>
      {keep && (
        <button type="button" className={`ke-lt ${kind} keep` + (kept ? ' on' : '')} aria-pressed={kept} aria-label={word} title={word}
          data-editor-cell="" data-deck-id={`${id}-${field}-keep`} disabled={disabled} onKeyDown={gridKey} onClick={() => onPick(field, null)}>
          <Keep /><span className="ke-lt-word">{word}</span>
        </button>
      )}
      {choices.map((e) => (
        <Choice key={`${e.foreign ? 'x' : ''}${e.id}`} catalog={catalog} field={field} entry={e} scene={scene}
          on={!kept && value === e.id} ghost={kept && base?.[field] === e.id}
          disabled={disabled} deckId={`${id}-${field}-${hexId(e.id)}`} onPick={(v) => onPick(field, v)} />
      ))}
    </div>
  );
}

// ---- voices ----

/** Plays the creator's clip of a voice (Game art looks/voice/); `ok`: null until known, false without clips. A clip is
 *  fetched and played from an object URL: WebKitGTK (the Linux launcher) plays no media from a custom scheme
 *  (kiln-asset://, GStreamer "FormatError") though fetch() reads it. `load(value)` fetches one ahead of a click, so
 *  play() starts inside the click (browsers' autoplay rules). */
function useVoice(probe) {
  const generation = useArtworkGeneration();
  const [ok, setOk] = React.useState(null);
  const audio = React.useRef(null);
  const clips = React.useRef(new Map()); // value -> Promise<object URL | null>
  const ready = React.useRef(new Map()); // value -> object URL, once fetched
  const wanted = React.useRef(null); // the last clip asked for: a slower fetch never plays over a newer pick
  const load = React.useCallback((value) => {
    const m = clips.current;
    if (!m.has(value)) {
      m.set(value, fetchArtwork(lookArt('voice', value))
        .then((r) => (r.ok ? r.blob() : null))
        .then((b) => {
          if (!b?.size || m.get(value) == null) return null;
          const url = URL.createObjectURL(b);
          ready.current.set(value, url);
          return url;
        }, () => null));
    }
    return m.get(value);
  }, [generation]);
  React.useEffect(() => {
    if (probe == null || typeof Audio === 'undefined') return undefined;
    let live = true;
    const a = new Audio();
    load(probe).then((url) => {
      if (!live) return;
      if (!url) { setOk(false); return; }
      a.preload = 'metadata';
      a.addEventListener('loadedmetadata', () => live && setOk(true), { once: true });
      a.addEventListener('error', () => live && setOk(false), { once: true });
      a.src = url;
    });
    return () => { live = false; a.removeAttribute('src'); };
  }, [probe, load, generation]);
  React.useEffect(() => () => {
    audio.current?.pause();
    for (const url of ready.current.values()) URL.revokeObjectURL(url);
    ready.current.clear();
    clips.current.clear();
  }, [generation]);
  const play = React.useCallback((value) => {
    if (!ok || value == null) return;
    const start = (url) => {
      if (!url) return;
      audio.current?.pause();
      const a = new Audio(url);
      audio.current = a;
      a.play().catch(() => {});
    };
    wanted.current = value;
    const url = ready.current.get(value);
    if (url) start(url); else load(value).then((u) => wanted.current === value && start(u));
  }, [ok, load]);
  return { ok, play, load };
}

// ---- mods ----

/** {name, lib} of a mod by id: its Library name and entry, else its id made readable. */
function useModInfo(known = []) {
  const lib = useLibrary(null);
  return React.useCallback((modId) => {
    if (!modId) return null;
    const entry = lib.data?.find((l) => l.id === modId) ?? null;
    const named = known.find((m) => m.id === modId)?.name;
    return { id: modId, name: entry?.name || named || readable(modId), lib: entry };
  }, [lib.data, known]);
}

function ModMark({ mod }) {
  if (mod?.lib) return <ModIcon kind={mod.lib.kind} entry={iconRef(mod.lib.kind, mod.lib, null)} />;
  return <ArtImage className="k-mod-icon" src={EMBLEMS.kiln} alt="" aria-hidden="true" draggable={false} />;
}

/** A mod's look on the character: its picture, its name and its mod's name and icon; `onTakeOff` takes it off. */
export function ModCard({ pic, name, mod, onTakeOff, disabled, deckId, field }) {
  return (
    <div className="ke-mc" data-look-mod={field}>
      <span className="ke-mc-pic">{pic}</span>
      <span className="ke-mc-text">
        <span className="ke-mc-name">{name}</span>
        <span className="ke-mc-mod"><ModMark mod={mod} />{mod?.name ?? t('editor.look.someMod')}</span>
      </span>
      {onTakeOff && <Button size="s" disabled={disabled} data-deck-id={deckId} onClick={onTakeOff}>{t('editor.look.takeOff')}</Button>}
    </div>
  );
}

/** The picture of a field's value on a mod card: the swatch or style picture when the game knows it, a mod's own (its
 *  colour, its picture, the game style it is like, its item's icon), else the tab's picture. `ml`: the mod's look in
 *  looks.json, when Kiln has read it. */
function modPic(catalog, field, value, ml = null) {
  if (COLOR_FIELDS.includes(field) && swatch(catalog, field, value)) return <span className="ke-mc-sw" style={{ '--sw': swatch(catalog, field, value) }} />;
  if ((field === 'hair' || field === 'beard') && gameKnows(catalog, field, value) && value) return <Art src={lookArt(field, value)}><Glyph id={field} /></Art>;
  const glyph = <Glyph id={field === 'preset' ? 'body' : field} />;
  if (ml?.hex) return <span className="ke-mc-sw" style={{ '--sw': ml.hex }} />;
  if (ml?.preview) return <Art src={artUrl(ml.preview)}>{glyph}</Art>;
  if (ml?.base && catalog.entry(field, ml.base)) return <Art src={lookArt(field, ml.base)}>{glyph}</Art>;
  const it = gameItems[String(value >>> 0)];
  if (it?.modded && it.icon) return <Art src={`${ASSET_BASE}${it.icon}`}>{glyph}</Art>;
  return glyph;
}

/** A mod's look of a field in looks.json (a race, a colour, a hairstyle or beard), or null. */
function modLookOf(modLooks, field, value) {
  if (!modLooks || !value) return null;
  if (field === 'preset') return modLooks.presets.get(value >>> 0) ?? null;
  if (COLOR_FIELDS.includes(field)) return modLooks.colors.get(value >>> 0) ?? null;
  if (field === 'hair' || field === 'beard') return modLooks.items.get(value >>> 0) ?? null;
  return null;
}

/** Kiln's look layer on a save as cards: {field: {pic, name, mod}}. A value the game knows by its own name; a mod's look
 *  Kiln has read (looks.json) by its name and mod; a mod's hairstyle or beard of the mod overlay by the item's name and
 *  mod; else what it is ("A mod's skin colour"). */
function layerCards(catalog, layer, modInfo, modLooks = null) {
  const out = {};
  for (const f of layerFields(layer)) {
    const v = f === 'body' ? layer.body : layer[f];
    const it = gameItems[String(v >>> 0)];
    const ml = modLookOf(modLooks, f, v);
    let name, mod = null;
    if (gameKnows(catalog, f, v)) name = f === 'hair' || f === 'beard' ? styleName(t, catalog, f, v, gameItem) : COLOR_FIELDS.includes(f) ? t(`editor.look.${f}`) : lookLabel(t, catalog, f, v);
    else if (ml) { name = lookName(ml); mod = ml.mod ? modInfo(ml.mod) : null; }
    else if (it?.modded) { name = gameItem(v) || it.en; mod = modInfo(it.mod); }
    else name = t(`editor.look.modKinds.${f}`);
    out[f] = { pic: modPic(catalog, f, v, ml), name, mod };
  }
  return out;
}

/** A profile name that names a mod's look ("mod:block"; a game style's name is "Hair: …" or "Beard: …"). */
const isModName = (name) => typeof name === 'string' && name.includes(':') && !/^(hair|beard): /i.test(name);

/** A profile's mod look names ("mod:block") as cards: {field: {pic, name, mod}}. */
function profileModCards(v, modInfo) {
  const out = {};
  for (const f of PROFILE_FIELDS) {
    const name = v[f];
    if (!isModName(name)) continue;
    const [mod, ...rest] = name.split(':');
    out[f] = { pic: <Glyph id={f === 'preset' ? 'body' : f} />, name: readable(rest.join(':')) || t(`editor.look.modKinds.${f}`), mod: modInfo(mod) };
  }
  return out;
}

/** A body part slot's name: the launcher's word for a BodyPartSlot, else the slot made readable. */
function partName(slot) {
  const key = String(slot).toLowerCase();
  return SLOT_AT[key] ? t(`editor.look.slots.${key}`) : readable(slot);
}

/** A body part: where it goes on the body (`word` and `pic` for a mod's place), its name and its mod. */
function PartCard({ slot, name, mod, onTakeOff, disabled, deckId, word = null, pic = null }) {
  return (
    <div className="ke-mc part" data-look-part={slot}>
      <span className="ke-mc-pic">{pic ?? <SlotFigure slot={slot} />}</span>
      <span className="ke-mc-text">
        <span className="ke-mc-slot">{word ?? partName(slot)}</span>
        <span className="ke-mc-name">{name}</span>
        {mod && <span className="ke-mc-mod"><ModMark mod={mod} />{mod.name}</span>}
      </span>
      {onTakeOff && <Button size="s" disabled={disabled} data-deck-id={deckId} onClick={onTakeOff}>{t('editor.look.takeOff')}</Button>}
    </div>
  );
}

function Empty({ tab, line }) {
  return <div className="ke-le-empty"><Glyph id={tab} /><p>{line}</p></div>;
}

const pct = (f) => `${Math.round(f * 100)}%`;

const HEIGHTS = [0.8, 0.9, 1, 1.1, 1.25];
const WIDTHS = [0.85, 1, 1.15];

/** A profile's body size as figure tiles: height, then width (a width left out follows the height). */
function SizeTiles({ value, onChange, disabled, look, scene, keepWord, labelledBy, id = 'profile-look' }) {
  const shape = value ?? null;
  // a size without a height has the game's (Kiln reads 1); a width left out follows the height
  const h = shape ? shape.height ?? 1 : undefined, w = shape?.width;
  const set = (k, x) => {
    const next = { ...(shape ?? {}) };
    if (x == null) delete next[k]; else next[k] = x;
    onChange(Object.keys(next).length ? next : null);
  };
  const tiles = (k, list, now, keepTile) => {
    const all = now != null && !list.includes(now) ? [now, ...list] : list;
    return (
      <div className="ke-lg size" data-look-field={k} data-editor-grid="" role="group" aria-labelledby={labelledBy}>
        {keepTile}
        {all.map((x) => {
          const s = k === 'height' ? { height: x, width: w } : { height: h ?? 1, width: x };
          const label = `${t(k === 'height' ? 'editor.look.height' : 'editor.look.width')} ${pct(x)}`;
          return (
            <button key={x} type="button" className={'ke-lt size' + (now === x ? ' on' : '')} aria-pressed={now === x} aria-label={label} title={label}
              data-editor-cell="" data-deck-id={`${id}-${k}-${Math.round(x * 100)}`} disabled={disabled} onKeyDown={gridKey} onClick={() => set(k, x)}>
              <span className="ke-lt-pic"><FigureIcon view="tall" look={look} colors={scene.colors} styles={scene.styles} shape={s} /></span>
              <span className="ke-lt-word">{pct(x)}</span>
            </button>
          );
        })}
      </div>
    );
  };
  const keepTile = (k, word, on, onClick) => (
    <button type="button" className={'ke-lt size keep' + (on ? ' on' : '')} aria-pressed={on} aria-label={word} title={word}
      data-editor-cell="" data-deck-id={`${id}-${k}-keep`} disabled={disabled} onKeyDown={gridKey} onClick={onClick}>
      <Keep /><span className="ke-lt-word">{word}</span>
    </button>
  );
  return (
    <>
      <h4 className="ke-lg-title">{t('editor.look.height')}</h4>
      {tiles('height', HEIGHTS, h, keepTile('height', keepWord, !shape, () => onChange(null)))}
      <h4 className="ke-lg-title">{t('editor.look.width')}</h4>
      <p className="ke-add-line">{t('editor.look.widthHelp', { version: MIN_KILN.width })}</p>
      {tiles('width', WIDTHS, w, keepTile('width', t('editor.look.widthFollows'), w == null, () => set('width', null)))}
    </>
  );
}

// ---- putting mod looks on (the save editor) ----

/** The body part slots of Kiln's look layer (Kiln.Visuals BodyPartSlot; hair and beard have tabs of their own). */
const PART_SLOTS = ['Head', 'EyeBrow', 'Neck', 'Collar', 'Chest', 'Waist', 'Crotch', 'UpperArms', 'LowerArms', 'Hands', 'UpperLegs', 'LowerLegs', 'Feet'];
const sameSlot = (a, b) => String(a).toLowerCase() === String(b).toLowerCase();
const COLOR_ORDER = ['skin', 'hairColor', 'beardColor', 'eyes', 'eyeBrows'];
/** A look's name: its own, else its block's made readable ("character-looks:ember-skin" -> "Ember skin"). */
const lookName = (e) => e.displayName || e.name || readable(String(e.key ?? '').split(':').slice(1).join(':')) || hexId(e.id);
/** A game body part's name: the game's own text for its item, else the table's without its slot ("Head: Old" -> "Old"). */
const partWord = (p) => gameItem(p.id) || String(p.name ?? '').replace(/^[^:]+:\s*/, '');
/** A mod look's picture url (looks.json's are the editor art's; asked past the cache once new art came). */
const artUrl = (rel) => lookDataUrl(`${ASSET_BASE}${rel}`);

/** What a mod look's unlock rule (looks.json `unlock`: null for anyone) says on its tile: a knowledge one is the game's
 *  knowledge, any other the mod's own rule (LookUnlock.When). */
const lockWord = (unlock) => (!unlock ? null : /^knowledge:/i.test(unlock) ? t('editor.look.locked') : t('editor.look.lockedMod'));

/** A tile that puts a mod's look (or a body part) on: its picture and name, `on` while the character wears it, `locked`
 *  its unlock rule (null: anyone may wear it). */
function AddTile({ kind, name, on, locked, disabled, deckId, dataKey, onPick, sw, children }) {
  const title = [name, lockWord(locked)].filter(Boolean).join(' · ');
  return (
    <button type="button" className={`ke-lt ${kind} add` + (on ? ' on' : '')} aria-pressed={!!on} aria-label={title} title={title} data-editor-cell=""
      data-deck-id={deckId} data-look-add={dataKey} disabled={disabled} onKeyDown={gridKey} onClick={onPick} style={sw ? { '--sw': sw } : undefined}>
      {children}
      {locked && <Lock />}
    </button>
  );
}

/** One row of tiles under its title. */
function AddRow({ title, kind, children }) {
  const uid = React.useId();
  return <>
    <h5 className="ke-lg-title" id={uid}>{title}</h5>
    <div className={'ke-lg ' + kind} data-editor-grid="" role="group" aria-labelledby={uid}>{children}</div>
  </>;
}

/** One sentence: the game's Kiln runtime is older than one that reads these looks (`none`: the game has no Kiln at all);
 *  the Runtime page updates it. */
function RuntimeLine({ need, none = false }) {
  const navigate = useNavigate();
  return (
    <div className="ke-add-line warn" role="note" data-testid="look-runtime-old">
      <p>{t(none ? 'editor.look.runtimeNone' : 'editor.look.runtimeOld', { version: need })}</p>
      <Button size="s" data-deck-id="look-open-runtime" onClick={() => navigate('/runtime')}>{t('common.openRuntime')}</Button>
    </div>
  );
}

/** One sentence naming the enabled mods whose looks Kiln has not read yet. */
function PendingLine({ mods, modInfo }) {
  if (!mods.length) return null;
  return <p className="ke-add-line" role="note" data-testid="look-pending">{t('editor.look.pending', { mods: mods.map((m) => modInfo(m.id).name).join(', ') })}</p>;
}

/** The enabled mods' races, colours, hairstyles and beards as tiles, grouped by mod with its name and icon. */
function ModLookPicker({ groups, catalog, layer, mods, modInfo, scene, can, disabled, onRace, onField }) {
  return groups.map((g) => {
    const mod = modInfo(g.mod.id);
    const styleTile = (field, it) => {
      const head = <FigureIcon view="head" look={{ body: field === 'beard' ? 1 : scene.body }} colors={scene.colors}
        styles={{ hair: field === 'hair' ? lookName(it) : scene.styles.hair, beard: field === 'beard' ? lookName(it) : null }} />;
      const like = it.base && catalog.entry(field, it.base) ? <Art src={lookArt(field, it.base)}>{head}</Art> : head;
      return (
        <AddTile key={it.id} kind="style" name={lookName(it)} on={layer?.[field] === it.id} locked={it.unlock} dataKey={it.key}
          deckId={`look-add-${field}-${hexId(it.id)}`} disabled={disabled || !can(field)} onPick={() => onField(field, it.id)}>
          <span className="ke-lt-pic">{it.preview ? <Art src={artUrl(it.preview)}>{like}</Art> : like}</span>
          <span className="ke-lt-n">{lookName(it)}</span>
        </AddTile>
      );
    };
    return (
      <section key={g.mod.id} className="ke-add" data-look-mod-group={g.mod.id}>
        <h4 className="ke-add-head"><ModMark mod={mod} /><span>{mod.name}</span></h4>
        {g.presets.length > 0 && <AddRow title={t('editor.look.races')} kind="portrait">
          {g.presets.map((p) => {
            const pl = presetLook(p);
            const own = pl ? sceneWith(catalog, pl, mods) : null;
            const fig = <FigureIcon look={{ body: pl?.body }} colors={own?.colors} styles={own?.styles} ghost={!pl} />;
            return (
              <AddTile key={p.id} kind="portrait" name={[lookName(p), p.group].filter(Boolean).join(' · ')} on={layer?.preset === p.id} locked={p.unlock}
                dataKey={p.key} deckId={`look-add-preset-${hexId(p.id)}`} disabled={disabled || !pl || !can('preset')} onPick={() => onRace(p)}>
                <span className="ke-lt-pic">{p.preview ? <Art src={artUrl(p.preview)}>{fig}</Art> : fig}</span>
                <span className="ke-lt-n">{lookName(p)}</span>
              </AddTile>
            );
          })}
        </AddRow>}
        {COLOR_ORDER.filter((f) => g.colors[f]?.length).map((f) => (
          <AddRow key={f} title={t(`editor.look.${f}`)} kind="swatch">
            {g.colors[f].map((c) => (
              <AddTile key={c.id} kind="swatch" name={lookName(c)} on={layer?.[f] === c.id} locked={c.unlock} dataKey={`${f}:${c.key}`} sw={c.hex}
                deckId={`look-add-${f}-${hexId(c.id)}`} disabled={disabled || !can(f)} onPick={() => onField(f, c.id)}>
                <span className="ke-lt-sw" aria-hidden="true" />
              </AddTile>
            ))}
          </AddRow>
        ))}
        {['hair', 'beard'].filter((f) => g[f].length).map((f) => (
          <AddRow key={f} title={t(`editor.look.${f}`)} kind="style">{g[f].map((it) => styleTile(f, it))}</AddRow>
        ))}
      </section>
    );
  });
}

/** The colours a part in a place has when none is picked (the character's own), and those to pick from beside any
 *  other. */
const OWN_COLORS = ['skin', 'eyeBrows', 'eyes'];
const PALETTE = ['#ffffff', '#c8c8c8', '#8a8a8a', '#4a4a4a', '#151515', '#e9c9a5', '#c08a5b', '#8a5a35', '#5b3a24', '#f2d675',
  '#d9822b', '#b8432a', '#7a1f1f', '#e76a9a', '#8e4bb8', '#4b4fb8', '#2f7ad1', '#35b6c9', '#2e9e6b', '#5f8f2f', '#a7c940', '#f4c430'];
const hex6 = (n) => `#${(n & 0xffffff).toString(16).padStart(6, '0')}`;

/** The three colours of a part in a place: a chip each, and under them the palette of the chip that is open. `own`: the
 *  character's colours as "#rrggbb" (or null), what a chip without a colour of its own shows. */
function PlaceColors({ place, colors, own, disabled, onColors }) {
  const env = useEditorEnv();
  const [open, setOpen] = React.useState(null);
  const at = (i) => colors?.[i] ?? null;
  const set = (i, c) => onColors([0, 1, 2].map((k) => (k === i ? c : at(k))));
  const shown = (i) => (at(i) != null ? hex6(at(i)) : own[i]);
  return <>
    <h5 className="ke-lg-title">{t('editor.look.colours')}</h5>
    <div className="ke-lg swatch" data-editor-grid="" role="group" aria-label={t('editor.look.colours')} data-testid="look-place-colors">
      {[0, 1, 2].map((i) => (
        <AddTile key={i} kind={'swatch chip' + (at(i) == null ? ' own' : '')} on={open === i} disabled={disabled} sw={shown(i)} dataKey={`colour-${i + 1}`}
          name={`${t('editor.look.colourN', { n: i + 1 })}: ${at(i) == null ? t('editor.look.colourOwn') : hex6(at(i))}`}
          deckId={`look-place-${place}-colour-${i + 1}`} onPick={() => setOpen(open === i ? null : i)}>
          <span className="ke-lt-sw" aria-hidden="true" /><span className="ke-lt-num" aria-hidden="true">{i + 1}</span>
        </AddTile>
      ))}
    </div>
    {open != null && !disabled && (
      <div className="ke-lg swatch palette" data-editor-grid="" role="group" aria-label={t('editor.look.colourN', { n: open + 1 })} data-testid="look-place-palette">
        <AddTile kind="swatch keep" name={t('editor.look.colourOwn')} on={at(open) == null} dataKey="own" deckId={`look-place-${place}-own`}
          onPick={() => set(open, null)}>
          <Keep /><span>{t('editor.look.colourOwn')}</span>
        </AddTile>
        {PALETTE.map((h) => (
          <AddTile key={h} kind="swatch" name={h} on={at(open) === parseInt(h.slice(1), 16)} sw={h} dataKey={h} deckId={`look-place-${place}-${h.slice(1)}`}
            onPick={() => set(open, parseInt(h.slice(1), 16))}>
            <span className="ke-lt-sw" aria-hidden="true" />
          </AddTile>
        ))}
        {!env.deck && (
          <label className="ke-lt swatch custom" title={t('editor.look.colourAnother')}>
            <input type="color" aria-label={t('editor.look.colourAnother')} value={shown(open) ?? '#888888'}
              onChange={(e) => set(open, parseInt(e.target.value.slice(1), 16))} />
          </label>
        )}
      </div>
    )}
  </>;
}

/** What the picture doesn't show of a part the game hides: the regions of the body it takes away, and that clothes and
 *  gear can hide the part itself. */
function NotShown({ regions, gear = false, modLooks }) {
  if (!regions?.length && !gear) return null;
  const word = (key) => modLooks.regions.get(String(key).toLowerCase())?.name ?? readable(String(key).split(':').slice(1).join(':') || key);
  return <>
    {regions?.length > 0 && <p className="ke-add-line" role="note" data-testid="look-regions">{t('editor.look.regionsHidden', { names: regions.map(word).join(', ') })}</p>}
    {gear && <p className="ke-add-line" role="note" data-testid="look-gear">{t('editor.look.gearHides')}</p>}
  </>;
}

/** The mods' places: for each, "None" and every part a mod has for it, then the worn part's colours. */
function PlacePicker({ groups, layer, modInfo, modLooks, own, disabled, onPick, onColors }) {
  return groups.map(({ place, parts }) => {
    const worn = layer?.places?.[place.key] ?? null;
    const picked = parts.find((p) => p.id === worn?.part) ?? null;
    const owner = modInfo(place.mod);
    return (
      <section key={place.key} className="ke-add" data-look-place={place.key}>
        <h4 className="ke-add-head"><ModMark mod={owner} /><span>{place.name}</span><span className="ke-add-by">{owner?.name}</span></h4>
        <div className="ke-lg part" data-editor-grid="" role="group" aria-label={place.name} data-look-field={`place-${place.key}`}>
          <AddTile kind="part hide" name={t('editor.look.placeNone')} on={!worn?.part} dataKey="none" deckId={`look-place-${place.key}-none`}
            disabled={disabled} onPick={() => onPick(place.key, null)}>
            <span className="ke-lt-pic"><Glyph id="parts" /></span><span className="ke-lt-word">{t('editor.look.placeNone')}</span>
          </AddTile>
          {parts.map((p) => {
            const mod = modInfo(p.mod);
            return (
              <AddTile key={p.id} kind="part" name={`${lookName(p)} · ${mod.name}`} on={worn?.part === p.id} locked={place.unlock} dataKey={p.key}
                deckId={`look-place-${place.key}-${hexId(p.id)}`} disabled={disabled} onPick={() => onPick(place.key, p.id)}>
                <span className="ke-lt-pic">{p.preview ? <Art src={artUrl(p.preview)}><Glyph id="parts" /></Art> : <Glyph id="parts" />}</span>
                <span className="ke-lt-mod"><ModMark mod={mod} /></span>
                <span className="ke-lt-word">{lookName(p)}</span>
              </AddTile>
            );
          })}
        </div>
        {picked && <PlaceColors place={place.key} colors={worn.colors} own={own} disabled={disabled} onColors={(c) => onColors(place.key, worn.part, c)} />}
        {picked && <NotShown regions={picked.regions} modLooks={modLooks}
          gear={picked.hiddenWith.length > 0 || picked.hiddenBy.length > 0 || picked.hiddenFor.some((f) => f === 'Hat' || f === 'Hood')} />}
      </section>
    );
  });
}

/** The body parts: a slot strip (each slot's place on a small figure), then the slot's choices: the game's part (none
 *  set), none (the slot hidden), the mods' parts and the game's own. */
function PartPicker({ layer, modParts, modInfo, modLooks, can, disabled, onPick }) {
  const slots = PART_SLOTS.filter((s) => gameParts(s).length || modParts.some((p) => sameSlot(p.slot, s)));
  const [slot, setSlot] = React.useState(slots[0] ?? 'Head');
  const uid = React.useId();
  const now = (s) => layerParts(layer).find(([x]) => sameSlot(x, s))?.[1] ?? null;
  const value = now(slot);
  const off = disabled || !can('parts');
  const word = partName(slot);
  return <>
    <div className="ke-lg slots" data-editor-grid="" role="group" aria-label={t('editor.look.tabs.parts')} data-testid="look-part-slots">
      {slots.map((s) => (
        <button key={s} type="button" className={'ke-lt slot' + (s === slot ? ' on' : '')} aria-pressed={s === slot} aria-label={partName(s)} title={partName(s)}
          data-editor-cell="" data-deck-id={`look-slot-${s}`} data-look-slot={s} onKeyDown={gridKey} onClick={() => setSlot(s)}>
          <span className="ke-lt-pic"><SlotFigure slot={s} /></span>
          <span className="ke-lt-word">{partName(s)}</span>
          {now(s) != null && <span className="ke-le-mark" aria-hidden="true" />}
        </button>
      ))}
    </div>
    <h4 className="ke-lg-title" id={uid}>{word}</h4>
    <div className="ke-lg part" data-editor-grid="" role="group" aria-labelledby={uid} data-look-field={`part-${slot}`}>
      <AddTile kind="part keep" name={t('editor.look.partGame')} on={value == null} deckId={`look-part-${slot}-game`} dataKey="game"
        disabled={off} onPick={() => onPick(slot, null)}>
        <Keep /><span className="ke-lt-word">{t('editor.look.partGame')}</span>
      </AddTile>
      <AddTile kind="part hide" name={t('editor.look.partHidden')} on={value === 0} deckId={`look-part-${slot}-none`} dataKey="none"
        disabled={off} onPick={() => onPick(slot, 0)}>
        <span className="ke-lt-pic"><SlotFigure slot={slot} /></span><span className="ke-lt-word">{t('editor.look.partHidden')}</span>
      </AddTile>
      {modParts.filter((p) => sameSlot(p.slot, slot)).map((p) => {
        const mod = modInfo(p.mod);
        return (
          <AddTile key={p.id} kind="part" name={`${lookName(p)} · ${mod.name}`} on={value === p.id} locked={p.unlock} dataKey={p.key}
            deckId={`look-part-${slot}-${hexId(p.id)}`} disabled={off} onPick={() => onPick(slot, p.id)}>
            <span className="ke-lt-pic">{p.preview ? <Art src={artUrl(p.preview)}><SlotFigure slot={slot} /></Art> : <SlotFigure slot={slot} />}</span>
            <span className="ke-lt-mod"><ModMark mod={mod} /></span>
            <span className="ke-lt-word">{lookName(p)}</span>
          </AddTile>
        );
      })}
      {gameParts(slot).map((p) => (
        <AddTile key={p.id} kind="part" name={partWord(p) || `${word} ${two(p.n)}`} on={value === p.id} deckId={`look-part-${slot}-${hexId(p.id)}`}
          dataKey={`game:${hexId(p.id)}`} disabled={off} onPick={() => onPick(slot, p.id)}>
          <span className="ke-lt-pic"><SlotFigure slot={slot} /></span><span className="ke-lt-n">{partWord(p) || two(p.n)}</span>
        </AddTile>
      ))}
    </div>
    <NotShown regions={modParts.find((p) => p.id === value)?.regions} modLooks={modLooks} />
  </>;
}

// ---- the editor ----

/**
 * The look editor: the character's view and the creator's tabs. `look`: the values shown as chosen ({field: id}; a
 * profile may leave a field out); `shown`: the look the view draws; `onPick(field, value)` (a profile's "as it is" tile
 * picks null). `keep` (a profile): {field: true} where the profile names nothing; `base[field]` then shows dimly;
 * `keepWord`: that tile's word, or a function of the field. `filter(field, entry)`: the choices offered. `mods`: {field:
 * card} of mod looks shown over a field; `kiln`: {shape, parts, mods} the panels of Kiln's tabs; `marks`: {tab: true}
 * where a mod changes something; `shape`, `parts`, `places`, `sceneMods`: the body size, parts, parts in mods' places and
 * mod looks the view draws
 * (LookViewport.jsx `scene`); `gameLook`: the game's own bytes under the mod looks (what the view falls back to for a mod
 * look it can't draw; default the drawn look). `top`: a banner over the tabs; `line`: the one short help line. `modded`: mod looks or
 * body parts are on, which a preset keeps (the body type tab says so). `id`: the prefix of the Deck's focus ids.
 */
export function LookEditor({ catalog, look, shown, onPick, disabled = false, keep = null, keepWord = '', base = null, filter = null,
  id = 'look', mods = {}, kiln = {}, marks = {}, shape = null, parts = null, places = null, sceneMods = undefined, gameLook = null, top = null, line = null,
  modded = false, modLooks = null }) {
  useLanguage();
  useCharacterPreview();
  const env = useEditorEnv();
  const uid = React.useId();
  const [tab, setTab] = React.useState('body');
  const [view, setView] = React.useState('body');
  const drawn = shown ?? look ?? {};
  const scene = React.useMemo(() => ({ ...sceneWith(catalog, drawn, modLooks), body: drawn.body }), [catalog, drawn, modLooks]);
  const voice = useVoice(catalog.listOf('voice')[0]?.id ?? null);
  // the Voice tab's clips ahead of a click
  const loadVoice = voice.load;
  React.useEffect(() => {
    if (tab === 'voice' && voice.ok) for (const e of catalog.listOf('voice')) loadVoice(e.id);
  }, [tab, voice.ok, loadVoice, catalog]);
  const pickTab = (next) => { setTab(next); setView(viewOf(next === 'body' ? 'preset' : next)); };
  const tabKey = (e) => {
    const step = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
    if (!step && e.key !== 'Home' && e.key !== 'End') return;
    e.preventDefault();
    const at = TABS.findIndex((x) => x.id === tab);
    const next = TABS[e.key === 'Home' ? 0 : e.key === 'End' ? TABS.length - 1 : (at + step + TABS.length) % TABS.length];
    pickTab(next.id);
    e.currentTarget.parentElement?.querySelector(`[data-look-tab="${next.id}"]`)?.focus();
  };
  const pick = (field, value) => {
    onPick(field, value);
    if (field === 'voice' && value != null) voice.play(value);
  };
  const cur = TABS.find((x) => x.id === tab);
  const ctx = { catalog, look, keep, keepWord, base, filter, onPick: pick, disabled, id, scene };
  const title = `${uid}-title`;
  // the chosen style's name in the player's language (the game's own text where Game art has it)
  const style = (tab === 'hair' || tab === 'beard') && !mods[tab] && drawn[tab] != null ? styleName(t, catalog, tab, drawn[tab], gameItem) : null;
  let body;
  if (tab === 'body') {
    body = <>
      <FieldGrid field="body" ctx={ctx} labelledBy={title} />
      <h4 className="ke-lg-title" id={`${uid}-preset`}>{t('editor.look.preset')}</h4>
      <FieldGrid field="preset" ctx={ctx} labelledBy={`${uid}-preset`} />
    </>;
  } else if (cur.kiln) {
    body = kiln[tab] ?? null;
  } else {
    body = <FieldGrid field={tab} ctx={ctx} labelledBy={title} />;
  }
  return (
    <div className="ke-le" data-tab={tab}>
      <LookViewport look={drawn} base={gameLook ?? drawn} mods={sceneMods} colors={scene.colors} styles={scene.styles} parts={parts} places={places} shape={shape}
        view={view} onView={setView} deckId={`${id}-view`} />
      <div className="ke-le-side">
        {top}
        <div className="segments ke-le-tabs" role="tablist" aria-label={t('editor.tabs.appearance')}>
          {TABS.map((x, i) => (
            <React.Fragment key={x.id}>
              {x.kiln && !TABS[i - 1].kiln && <span className="ke-le-sep" aria-hidden="true" />}
              <button type="button" role="tab" aria-selected={tab === x.id} aria-controls={`${uid}-panel`}
                // one Tab stop on the desktop (arrows move); on the Deck every tab is a pad focus stop
                tabIndex={env.deck || tab === x.id ? 0 : -1}
                className={'ke-le-tab' + (tab === x.id ? ' on active' : '') + (x.kiln ? ' kiln' : '')} title={t(x.title)} aria-label={t(x.title)}
                // the Deck shows no tooltip: its A hint names the tab, and the tab's name shows under it while it has focus
                // (deck-editor.css)
                data-deck-id={`${id}-tab-${x.id}`} data-deck-a={t(x.title)} data-look-tab={x.id} onKeyDown={tabKey} onClick={() => pickTab(x.id)}>
                <TabIcon tab={x} />
                {marks[x.id] && <span className="ke-le-mark" aria-hidden="true" />}
                {env.deck && <span className="ke-le-tab-name" aria-hidden="true">{t(x.title)}</span>}
              </button>
            </React.Fragment>
          ))}
        </div>
        <section className="ke-le-panel" role="tabpanel" id={`${uid}-panel`} aria-labelledby={title} data-look-panel={tab}>
          <header className="ke-le-head">
            <h3 className="k-sub" id={title}>{t(cur.title)}</h3>
            {style && <span className="ke-le-now">{style}</span>}
            {tab === 'voice' && voice.ok && (
              <button type="button" className="ke-le-play" aria-label={t('editor.look.play')} title={t('editor.look.play')} data-deck-id={`${id}-play`}
                disabled={drawn.voice == null} onClick={() => voice.play(drawn.voice)}>
                <svg viewBox="0 0 24 24" aria-hidden="true" focusable="false"><path d="M8 5.5v13l10.5-6.5z" /></svg>
              </button>
            )}
          </header>
          {cur.fields.map((f) => mods[f] && <React.Fragment key={f}>{mods[f]}</React.Fragment>)}
          <div className="ke-le-scroll">{body}</div>
          {(tab === 'body' || (!cur.kiln && line)) && (
            <p className="ke-le-line" role="note">{tab === 'body' ? t(modded ? 'editor.look.presetHintMods' : 'editor.look.presetHint') : line}</p>
          )}
        </section>
      </div>
    </div>
  );
}

/** The save editor's Appearance tab. */
export default function Appearance({ model, setModel }) {
  useLanguage();
  // the lists of the selected install's game build as Steam says it now (data/character-looks.json has one table per
  // build; the install record's buildId is the one from when the folder was added)
  const { game } = useGame();
  const status = useGameStatus(game?.id ?? null);
  const build = game ? currentBuild(game, status.data).build : null;
  const running = useSession((s) => s.running);
  const disabled = readOnly(model);
  const catalog = lookCatalog(build);
  const { looks: modLooks } = useModLooks(ASSET_BASE);
  const modInfo = useModInfo(modLooks.mods);
  // the save checks a new look against the table these pickers show (tauri-api.js writeSave)
  React.useEffect(() => { setLookBuild(build); }, [build]);
  const look = model.look;
  if (!look) {
    return <div className="ke-main"><Banner tone="warn" title={t('editor.look.unreadable')} /></div>;
  }
  const layer = model.lookLayer;
  // a layer Kiln's data has but this launcher can't read is never written over
  const editable = !disabled && !model.lookLayerError;
  const setLayer = (lookLayer) => { if (editable) setModel({ ...model, lookLayer }); };
  const apply = (r) => { if (editable && r) setModel({ ...model, look: r.look, lookLayer: r.layer }); };
  // the selected game's Kiln runtime: an older one than a pick needs would drop it (mod-looks.js MIN_KILN); unknown while
  // the game's status loads
  const runtime = status.data?.runtime?.receipt?.runtime?.version ?? null;
  const runtimeKnown = !!status.data;
  const can = (what) => runtimeReads(runtime, what);
  const pick = (field, value) => {
    if (disabled || value == null) return;
    // a preset sets every field of the game's look, as the creator's preset tile does; the mod looks over it stay (a mod
    // race's preset gives way to the picked one): the editor never drops a mod's look the player didn't take off
    const next = field === 'preset' ? withPreset(look, value, catalog) : { ...look, [field]: value };
    const lookLayer = clearLayer(layer, [field]);
    setModel({ ...model, look: next, lookLayer });
  };
  const shown = overLook(look, layer);
  const scene = { ...sceneWith(catalog, shown, modLooks), body: shown.body };
  const shape = layer ? shapeOf(layer.shape) : model.lookShape ?? null;
  const cards = layerCards(catalog, layer, modInfo, modLooks);
  // a mod's hairstyle or beard can hide a region of the body too, which the picture keeps
  const fieldRegions = (f) => (f === 'hair' || f === 'beard' ? modLooks.items.get(layer[f] >>> 0)?.regions : null);
  const fieldCard = (f) => <React.Fragment key={f}>
    <ModCard field={f} {...cards[f]} disabled={!editable} deckId={`look-mod-${f}`} onTakeOff={() => setLayer(clearLayer(layer, [f]))} />
    <NotShown regions={fieldRegions(f)} modLooks={modLooks} />
  </React.Fragment>;
  const mods = Object.fromEntries(Object.keys(cards).map((f) => [f, fieldCard(f)]));
  const parts = layerParts(layer);
  const partCards = parts.map(([slot, item]) => {
    const it = gameItems[String(item >>> 0)];
    const m = modLooks.items.get(item >>> 0);
    const name = item === 0 ? t('editor.look.partHidden') : m ? lookName(m) : it?.modded ? gameItem(item) || it.en
      : partWord(gameParts(PART_SLOTS.find((s) => sameSlot(s, slot)) ?? slot).find((p) => p.id === item) ?? {}) || t('editor.look.modPart');
    return <PartCard key={slot} slot={slot} name={name} mod={m ? modInfo(m.mod) : it?.modded ? modInfo(it.mod) : null} disabled={!editable}
      deckId={`look-part-${slot}`} onTakeOff={() => setLayer(withPart(layer, slot, null))} />;
  });
  // the parts in mods' places
  const placed = layerPlaces(layer);
  const placeCards = placed.map(([name, worn]) => {
    const place = modLooks.places.get(name.toLowerCase());
    const p = modLooks.placed.get(worn.part >>> 0);
    const [owner, ...rest] = name.split(':');
    return <PartCard key={name} slot={name} word={place?.name ?? readable(rest.join(':') || name)} pic={<Glyph id="parts" />}
      name={p ? lookName(p) : t('editor.look.modPart')} mod={modInfo(p?.mod ?? owner)} disabled={!editable} deckId={`look-place-${name}`}
      onTakeOff={() => setLayer(withPlace(layer, name, null))} />;
  });
  const worn = parts.length + placed.length;
  const places = placeGroups(modLooks);
  const own = OWN_COLORS.map((f) => scene.colors[f] ?? null);
  // the Mod looks tab's groups (a mod with only body parts has them on the Body parts tab)
  const groups = modGroups(modLooks).filter(showsModLooks);
  const pending = pendingMods(modLooks);
  const modParts = [...modLooks.items.values()].filter((it) => it.kind === 'part' && it.slot && it.enabled !== false && it.unlock !== 'Mods only');
  const sizeValue = layer?.shape ? { height: layer.shape.Height ?? 1, ...(layer.shape.Width != null ? { width: layer.shape.Width } : {}) } : null;
  const old = (what) => runtimeKnown && !can(what);
  // the runtime the offered mod looks need, when the game's is older: a race or colour needs the newer one, and so does a
  // mod Kiln has not read yet (a game Kiln older than that never reports a mod's races, colours or parts: starting the
  // game alone would not bring them, so the sentence comes before "start the game once")
  const modsNeed = (pending.length > 0 || groups.some((g) => g.presets.length || Object.keys(g.colors).length)) && old('preset') ? MIN_KILN.layer
    : groups.some((g) => g.hair.length || g.beard.length) && old('hair') ? MIN_KILN.style : null;
  const kiln = {
    shape: <>
      {old('shape') && <RuntimeLine need={MIN_KILN.layer} none={!runtime} />}
      <SizeTiles id="look-size" value={sizeValue} disabled={!editable || !can('shape')} look={shown} scene={scene} keepWord={t('editor.look.gameSize')}
        onChange={(v) => setLayer(withShape(layer, v ? { height: v.height ?? 1, width: v.width ?? null } : null))} />
    </>,
    parts: <>
      {places.length > 0 && old('places') ? <RuntimeLine need={MIN_KILN.places} none={!runtime} />
        : old('parts') && <RuntimeLine need={MIN_KILN.layer} none={!runtime} />}
      <PendingLine mods={pending} modInfo={modInfo} />
      {worn > 0 && <div className="ke-mcs" data-testid="look-layer-parts">{partCards}{placeCards}</div>}
      <NotShown regions={model.lookRegions} modLooks={modLooks} />
      {/* an older Kiln has no places: none offered */}
      {can('places') && <PlacePicker groups={places} layer={layer} modInfo={modInfo} modLooks={modLooks} own={own} disabled={!editable}
        onPick={(name, part) => setLayer(withPlace(layer, name, part))} onColors={(name, part, colors) => setLayer(withPlace(layer, name, part, colors))} />}
      <PartPicker layer={layer} modParts={modParts} modInfo={modInfo} modLooks={modLooks} can={can} disabled={!editable}
        onPick={(slot, item) => setLayer(withPart(layer, slot, item))} />
      {worn > 0 && (
        <Button size="s" disabled={!editable} data-deck-id="look-parts-clear" onClick={() => setLayer(clearLayer(layer, ['parts', 'places']))}>{t('editor.look.takeOffParts')}</Button>
      )}
    </>,
    mods: <>
      {model.lookLayerError && <p className="ke-note warn" role="note">{t('editor.look.layerUnreadable', { reason: model.lookLayerError })}</p>}
      {modsNeed && <RuntimeLine need={modsNeed} none={!runtime} />}
      <PendingLine mods={pending} modInfo={modInfo} />
      {!layerEmpty(layer) && layerFields(layer).length + worn > 0 && <>
        <div className="ke-mcs" data-testid="look-layer-cards">{Object.keys(cards).map(fieldCard)}{partCards}{placeCards}</div>
        <Button size="s" disabled={!editable} data-deck-id="look-layer-clear" onClick={() => setLayer(clearLayer(layer, ['body', ...ID_FIELDS, 'parts', 'places']))}>
          {t('editor.look.layerClear')}
        </Button>
      </>}
      {groups.length > 0 && (
        <ModLookPicker groups={groups} catalog={catalog} layer={layer} mods={modLooks} modInfo={modInfo} scene={scene} can={can} disabled={!editable}
          onRace={(p) => apply(pickRace(look, layer, p, catalog, modLooks))} onField={(f, id) => apply(pickModField(look, layer, f, id, catalog, modLooks))} />
      )}
      {groups.length === 0 && layerFields(layer).length + worn === 0 && !model.lookLayerError && <Empty tab="mods" line={t('editor.look.modsNone')} />}
    </>,
  };
  const marks = { shape: !!shape, parts: worn > 0, mods: layerFields(layer).length > 0 || worn > 0 };
  for (const x of TABS) if (x.fields.some((f) => cards[f])) marks[x.id] = true;
  const sceneMods = Object.fromEntries(layerFields(layer).map((f) => [f, layer[f]]));
  return (
    <div className="ke-look">
      <LookEditor catalog={catalog} look={look} shown={shown} onPick={pick} disabled={disabled} id="look" mods={mods} kiln={kiln} marks={marks}
        shape={shape} parts={layer?.parts ?? null} places={layer?.places ?? null} sceneMods={sceneMods} gameLook={look} modded={layerFields(layer).length > 0 || worn > 0}
        modLooks={modLooks}
        top={running ? <Banner tone="warn" title={t('editor.look.closeGame')}>{t('editor.look.closeGameBody')}</Banner> : null} />
    </div>
  );
}

/** The look a profile sets, decoded: {look, keep, base, captured, unknown} (shared by the editor and its summary). */
function profileState(catalog, v) {
  let captured = null;
  try {
    if (typeof v.data === 'string') captured = decodeLook(Uint8Array.from(atob(v.data), (c) => c.charCodeAt(0)));
  } catch { captured = null; }
  const look = {}, keep = {}, unknown = [];
  for (const f of PROFILE_FIELDS) {
    if (v[f] == null) { keep[f] = true; continue; }
    look[f] = resolveProfileName(catalog, f, v[f]);
    // a mod's look ("mod:block") shows as a card; any other name a newer game may know
    if (look[f] == null && !isModName(v[f])) unknown.push(v[f]);
  }
  const preset = look.preset ?? null;
  // what a field the profile does not name becomes: the named preset's, else the capture's (else the player's own)
  const base = preset != null ? withPreset(captured ?? {}, preset, catalog) : captured;
  const shown = { ...(base ?? {}) };
  for (const f of PROFILE_FIELDS) if (look[f] != null) shown[f] = look[f];
  return { look, keep, base, captured, unknown, preset, shown };
}

/** A small view of a profile's look for the profile editor's parts list: the figure and an "Edit look" button. */
export function ProfileLookSummary({ value, onEdit, disabled = false }) {
  useLanguage();
  useCharacterPreview();
  const catalog = lookCatalog(null);
  const s = profileState(catalog, value ?? {});
  const scene = sceneOf(catalog, s.shown);
  const named = PROFILE_FIELDS.some((f) => value?.[f] != null) || value?.parts != null || value?.shape != null;
  // the profile's mod looks and body parts, as the full editor (ProfileLook) draws them
  const sceneMods = Object.fromEntries(PROFILE_FIELDS.filter((f) => isModName(value?.[f])).map((f) => [f, value[f]]));
  return (
    <div className="ke-look-sum" data-testid="profile-look-summary">
      <LookViewport compact look={s.shown} mods={sceneMods} parts={value?.parts ?? null} colors={scene.colors} styles={scene.styles}
        shape={value?.shape ? { height: value.shape.height ?? 1, width: value.shape.width ?? value.shape.height ?? 1 } : null}
        view="body" label={t('editor.look.viewport')} />
      <div className="ke-look-sum-side">
        <p className="k-hint" role="note">{t(s.captured ? 'servers.characters.lookLineCaptured' : 'servers.characters.lookLineOwn')}</p>
        {!s.captured && !named && <p className="k-error-text" role="alert">{t('servers.characters.lookEmpty')}</p>}
        <Button variant="primary" disabled={disabled} onClick={onEdit} data-autofocus="">{t('servers.characters.lookEdit')}</Button>
      </div>
    </div>
  );
}

/** The look a server character profile sets (pages/servers/characters/ProfileEditor.tsx): `value` is the profile's
 *  `appearance.set` ({data?: base64 of the captured 38 bytes, body?, preset?, ... : CharacterCatalog names; parts?:
 *  {slot: name}; shape?: {height, width, ...}}). A picked tile names that field; the "as it is" tile takes the name out, so
 *  the field stays as the capture has it (or as the joining player has it, without a capture), or as the named preset
 *  sets it. A preset tile takes the other game names out, as the creator's preset tile resets the rest; the mod looks
 *  ("mod:block" names), body parts, body size and any member this launcher doesn't know stay (the server applies the
 *  preset first, then each named look and part). A mod's look and a body part show as cards with their mod and can be taken off;
 *  the size is picked from figure tiles (the factors it does not show stay as they are). `mods`: the server's mods
 *  ({id, name}), for their names. */
export function ProfileLook({ value, onChange, disabled = false, mods: serverMods = [] }) {
  useLanguage();
  // the newest table: a profile names the creator's choices by number, and the launcher can't tell which build a server
  // (a rented or remote one too) runs; the server reads the names against its own lists
  const catalog = lookCatalog(null);
  const modInfo = useModInfo(serverMods);
  const v = value ?? {};
  const s = profileState(catalog, v);
  const keepWord = (f) => (f !== 'preset' && s.preset != null ? t('servers.characters.lookFromPreset')
    : s.captured ? t('servers.characters.lookCaptured') : t('servers.characters.lookOwn'));
  const pick = (field, id) => {
    const next = { ...v };
    // a preset: the game names go (the preset sets them); mod looks, parts, size and unknown members stay
    if (field === 'preset' && id != null) for (const f of PROFILE_FIELDS) if (!isModName(v[f])) delete next[f];
    const name = id == null ? null : profileName(catalog, field, id);
    if (name == null) delete next[field]; else next[field] = name;
    onChange(next);
  };
  const drop = (change) => { const next = { ...v }; change(next); onChange(next); };
  const cards = profileModCards(v, modInfo);
  const fieldCard = (f) => <ModCard key={f} field={f} {...cards[f]} disabled={disabled} deckId={`profile-look-mod-${f}`} onTakeOff={() => drop((n) => { delete n[f]; })} />;
  const mods = Object.fromEntries(Object.keys(cards).map((f) => [f, fieldCard(f)]));
  const parts = Object.entries(v.parts ?? {});
  const partCards = parts.map(([slot, name]) => {
    const [mod, ...rest] = String(name).split(':');
    const own = rest.length > 0;
    return <PartCard key={slot} slot={slot} name={/^none$/i.test(name) ? t('editor.look.partHidden') : readable(own ? rest.join(':') : name)}
      mod={own ? modInfo(mod) : null} disabled={disabled} deckId={`profile-look-part-${slot}`}
      onTakeOff={() => drop((n) => { const p = { ...n.parts }; delete p[slot]; if (Object.keys(p).length) n.parts = p; else delete n.parts; })} />;
  });
  const scene = sceneOf(catalog, s.shown);
  const shape = v.shape ? { height: v.shape.height ?? 1, width: v.shape.width ?? v.shape.height ?? 1 } : null;
  const named = PROFILE_FIELDS.some((f) => v[f] != null) || v.parts != null || v.shape != null;
  const sceneMods = Object.fromEntries(PROFILE_FIELDS.filter((f) => isModName(v[f])).map((f) => [f, v[f]]));
  const kiln = {
    shape: <SizeTiles value={v.shape ?? null} disabled={disabled} look={s.shown} scene={scene} keepWord={t('servers.characters.lookOwn')}
      onChange={(shapeValue) => drop((n) => { if (shapeValue) n.shape = shapeValue; else delete n.shape; })} />,
    parts: parts.length ? <div className="ke-mcs" data-testid="profile-look-parts">{partCards}</div> : <Empty tab="parts" line={t('editor.look.partsNone')} />,
    mods: Object.keys(cards).length || parts.length
      ? <div className="ke-mcs">{Object.keys(cards).map(fieldCard)}{partCards}</div>
      : <Empty tab="mods" line={t('editor.look.modsNone')} />,
  };
  const marks = { shape: !!v.shape, parts: parts.length > 0, mods: Object.keys(cards).length > 0 || parts.length > 0 };
  for (const x of TABS) if (x.fields.some((f) => cards[f])) marks[x.id] = true;
  const top = <>
    {s.unknown.length > 0 && <Banner tone="warn" title={t('servers.characters.lookUnknown', { names: s.unknown.join(', ') })} />}
    {!s.captured && !named && <p className="k-error-text" role="alert">{t('servers.characters.lookEmpty')}</p>}
  </>;
  return (
    <div className="ke-look ke-look-profile">
      <LookEditor catalog={catalog} look={s.look} shown={s.shown} onPick={pick} disabled={disabled} keep={s.keep} keepWord={keepWord} base={s.base}
        id="profile-look" filter={(field, e) => profileName(catalog, field, e.id) != null} mods={mods} kiln={kiln} marks={marks}
        shape={shape} parts={v.parts ?? null} sceneMods={sceneMods} top={top} modded={marks.mods}
        line={t(s.captured ? 'servers.characters.lookLineCaptured' : 'servers.characters.lookLineOwn')} />
    </div>
  );
}
