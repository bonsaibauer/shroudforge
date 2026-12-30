// SPDX-License-Identifier: MIT
// The save editor's mod look pickers (Appearance.jsx: the Mod looks, Body parts and Body size tabs). The installed mods'
// looks come from the editor art's modded/looks.json (kiln-manage gameart::modded_looks, made from what Kiln.Blocks
// reports once the game has loaded a mod), read here on their own: the pickers list them whether or not a 3D view draws.
// A pick goes into the character as Kiln itself puts it there (`Appearance.Set`, docs/kiln/services/appearance.md): the
// look Kiln draws (`Of()`, the game's bytes with Kiln's layer over them) with the pick in it, split by
// AppearanceRuntime.Split's rules into what the game's bytes hold (only the game's own looks: owner pick D1) and Kiln's
// layer (the mod's look, the body size, the body parts). A race (a mod preset) is CharacterLook.WithPreset: the preset and
// every look it names, then the split. Each layer field needs a Kiln runtime that reads it (MIN_KILN).
import React from 'react';
import { ID_FIELDS, decodeLook, layerEmpty } from '../shared/character-look.mjs';
import { colorDistance, lookBases, lookDataUrl, readModLooks, subscribeLookData, MOD_LOOKS_PATH } from './look-parts.js';
import { compareKilnVersions } from '../../shell/voxelGuard';

// ---- the mods' looks ----

const NONE = readModLooks(null);
let cache = { url: null, promise: null };

/** modded/looks.json under the editor art's address `base` (platform.js ASSET_BASE) read (readModLooks), once per address
 *  and generation (resetLookData: new Game art, the mods changed). */
export function fetchModLooks(base) {
  const url = lookDataUrl(`${lookBases(base).editor}${MOD_LOOKS_PATH}`);
  if (cache.url !== url) {
    cache = { url, promise: fetch(url).then((r) => (r.ok ? r.json() : null)).catch(() => null).then((raw) => ({ looks: raw ? readModLooks(raw) : NONE, known: !!raw })) };
  }
  return cache.promise;
}

/** The installed mods' looks for the pickers: {looks (readModLooks), known: looks.json was read, ready}. */
export function useModLooks(base) {
  const [state, setState] = React.useState({ looks: NONE, known: false, ready: false });
  React.useEffect(() => {
    let live = true;
    const load = () => fetchModLooks(base).then((v) => { if (live) setState({ ...v, ready: true }); });
    load();
    // the art or the mods changed (resetLookData): read again
    const off = subscribeLookData(load);
    return () => { live = false; off(); };
  }, [base]);
  return state;
}

/** The enabled mods' looks a player may pick in the editor (a "Mods only" look is a mod's reward: Kiln's pickers don't
 *  offer it), grouped by mod in looks.json's order: [{mod: {id, name}, presets, colors: {field: [color]}, hair, beard,
 *  parts: [item]}]. */
export function modGroups(looks) {
  const offered = (e) => e.enabled !== false && e.unlock !== 'Mods only';
  const groups = new Map();
  const group = (mod) => {
    if (!groups.has(mod)) {
      const m = looks.mods.find((x) => x.id === mod);
      groups.set(mod, { mod: { id: mod, name: m?.name ?? null }, presets: [], colors: {}, hair: [], beard: [], parts: [] });
    }
    return groups.get(mod);
  };
  for (const m of looks.mods) if (m.enabled && m.report) group(m.id);
  for (const p of looks.presets.values()) if (offered(p) && p.mod) group(p.mod).presets.push(p);
  for (const c of looks.colors.values()) {
    if (!offered(c) || !c.mod) continue;
    for (const f of COLOR_KIND_FIELDS[c.kind] ?? []) (group(c.mod).colors[f] ??= []).push(c);
  }
  for (const it of looks.items.values()) {
    if (!offered(it) || !it.mod) continue;
    if (it.kind === 'hair' || it.kind === 'beard') group(it.mod)[it.kind].push(it);
    else if (it.slot) group(it.mod).parts.push(it);
  }
  return [...groups.values()].filter((g) => g.presets.length || g.hair.length || g.beard.length || g.parts.length || Object.keys(g.colors).length);
}

/** The places the installed mods make that the editor offers, each with the parts any enabled mod has for it:
 *  [{place: {key, name, unlock, ...}, parts: [placed]}], in looks.json's order. A "Mods only" place, a disabled mod's, or
 *  one without a part isn't offered. */
export function placeGroups(looks) {
  const parts = [...looks.placed.values()].filter((p) => p.enabled !== false);
  return [...looks.places.values()].filter((place) => place.enabled !== false && place.unlock !== 'Mods only')
    .map((place) => ({ place, parts: parts.filter((p) => p.place.toLowerCase() === place.key.toLowerCase()) }))
    .filter((g) => g.parts.length > 0);
}

/** A group with something for the Mod looks tab (a race, a colour, a hairstyle or a beard): a mod with only body parts
 *  has them on the Body parts tab, and nothing under its name here. */
export const showsModLooks = (g) => g.presets.length > 0 || g.hair.length > 0 || g.beard.length > 0 || Object.keys(g.colors).length > 0;

/** The enabled mods whose looks Kiln has not read yet (the game has not loaded them since they were added). */
export const pendingMods = (looks) => looks.mods.filter((m) => m.enabled && m.pending);

/** The look fields a mod colour of a kind may go in (a hair colour is a beard's too: Kiln.Visuals' Split). */
export const COLOR_KIND_FIELDS = { skin: ['skin'], hair: ['hairColor', 'beardColor'], beard: ['beardColor', 'hairColor'], eyes: ['eyes'], eyeBrows: ['eyeBrows'] };

// ---- the runtime that reads a pick ----

/** The first Kiln runtime that reads each layer field: a mod's hairstyle and beard since 33.17 (HairBlocks); a mod's
 *  colours and races (ModLooks, CharacterLookBlocks), body parts (Parts) and the body size (Shape) since 33.18; a part in
 *  a mod's place (Places, BodyPlaceBlock) since 33.34. An older runtime drops what it doesn't know when it writes the
 *  layer again, so the editor doesn't write it. */
export const MIN_KILN = { style: '0.2.0-dev.33.17', layer: '0.2.0-dev.33.18', places: '0.2.0-dev.33.34', width: '0.2.0-dev.33.34' };
/** What a pick writes: a mod's hairstyle or beard ('hair', 'beard'), a mod's place ('places'), or anything else in the
 *  layer. */
export const pickNeeds = (what) => (what === 'hair' || what === 'beard' ? MIN_KILN.style : what === 'places' ? MIN_KILN.places : MIN_KILN.layer);
/** Whether the game's Kiln runtime (`version`: its receipt's; null: none) reads a pick of `what`. */
export function runtimeReads(version, what) {
  if (!version) return false;
  const c = compareKilnVersions(String(version), pickNeeds(what));
  return c !== null && c >= 0;
}

// ---- Kiln's split ----

const rgb = (hex) => {
  const n = parseInt(String(hex ?? '').replace('#', ''), 16);
  return Number.isFinite(n) ? [n >> 16, (n >> 8) & 255, n & 255] : null;
};
/** The look field whose list a colour kind is (CharacterCatalog.Colors(kind); beard: hair). */
const KIND_FIELD = { skin: 'skin', hair: 'hairColor', beard: 'hairColor', eyes: 'eyes', eyeBrows: 'eyeBrows' };

/** CharacterCatalog.Nearest: the game colour of `field`'s list closest to `color` (redmean; the first of a tie); 0 for none. */
export function nearestColor(catalog, field, color) {
  let best = 0, d = Infinity;
  if (!color) return 0;
  for (const e of catalog.listOf(field)) {
    const s = rgb(e.swatch);
    if (!s) continue;
    const x = colorDistance(s, color);
    if (x < d) { best = e.id; d = x; }
  }
  return best;
}

/** ModLooks.BaseOf: a mod colour's base, else the game colour of its kind closest to it. */
const baseOf = (catalog, c) => c.base || nearestColor(catalog, KIND_FIELD[c.kind] ?? 'skin', c.color);

const isGameStyle = (catalog, v) => !v || !!catalog.entry('hair', v) || !!catalog.entry('beard', v);

/** The empty layer. */
export const NO_LAYER = () => ({ body: null, shape: null, parts: null, places: null, ...Object.fromEntries(ID_FIELDS.map((f) => [f, 0])) });

/** The look Kiln draws for the bytes `look` and the layer (`Appearance.Of`): every field, the body size, parts and
 *  places. */
export function lookOf(look, layer) {
  const out = { ...look, shape: layer?.shape ?? null, parts: layer?.parts ?? null, places: layer?.places ?? null };
  if (layer?.body != null) out.body = layer.body;
  for (const f of ID_FIELDS) if (layer?.[f]) out[f] = layer[f];
  return out;
}

/**
 * AppearanceRuntime.Split: `want` (a look as lookOf makes it) into the game's bytes and Kiln's layer, the bytes now
 * `current`. Every id a game list has goes into the bytes; a mod's (or a body other than 0 and 1) goes into the layer and
 * the bytes keep one every game draws: a mod preset's base, a mod style's like-style, a mod colour's base (or the game
 * colour of the field's list closest to it), else the current one. The body size, parts and places go into the layer.
 * Returns {look, layer} (layer null when empty).
 */
export function split(want, current, catalog, mods) {
  const o = NO_LAYER();
  o.shape = want.shape ?? null;
  o.places = want.places ?? null;
  const g = { ...want };
  delete g.shape;
  delete g.parts;
  delete g.places;
  if (want.body !== 0 && want.body !== 1) {
    o.body = want.body;
    g.body = current.body;
  }
  if (!want.preset) g.preset = current.preset;
  else if (!catalog.entry('preset', want.preset)) {
    o.preset = want.preset;
    const b = mods.presets.get(want.preset >>> 0)?.base ?? 0;
    g.preset = catalog.entry('preset', b) ? b : current.preset;
  }
  if (want.voice && !catalog.entry('voice', want.voice)) {
    o.voice = want.voice;
    g.voice = current.voice;
  }
  const preset = catalog.entry('preset', g.preset) ?? catalog.entry('preset', current.preset);
  for (const f of ['hair', 'beard']) {
    if (isGameStyle(catalog, want[f])) continue;
    o[f] = want[f];
    const m = mods.items.get(want[f] >>> 0);
    g[f] = m?.base && m.base !== 0 && isGameStyle(catalog, m.base) ? m.base
      : isGameStyle(catalog, current[f]) ? current[f]
        : preset && isGameStyle(catalog, preset[f]) ? preset[f] : 0;
  }
  for (const f of ['hairColor', 'beardColor', 'skin', 'eyeBrows', 'eyes']) {
    const v = want[f];
    if (!v || catalog.entry(f, v)) continue;
    o[f] = v;
    const m = mods.colors.get(v >>> 0);
    if (!m) { g[f] = current[f]; continue; }
    const hairy = f === 'hairColor' || f === 'beardColor';
    const same = hairy ? m.kind === 'hair' || m.kind === 'beard' : m.kind === f;
    const b = same ? baseOf(catalog, m) : nearestColor(catalog, f, m.color);
    g[f] = catalog.entry(f, b) ? b : current[f];
  }
  const parts = Object.entries(want.parts ?? {}).filter(([s]) => !/^(hair|beard)$/i.test(s));
  o.parts = parts.length ? Object.fromEntries(parts) : null;
  return { look: g, layer: layerEmpty(o) ? null : o };
}

/** A mod look in one field (`Appearance.Set(Of() with field = id)`): {look, layer}. */
export function pickModField(look, layer, field, id, catalog, mods) {
  return split({ ...lookOf(look, layer), [field]: id >>> 0 }, look, catalog, mods);
}

/** The look a mod preset sets (its `look`: the 38 bytes as hex, every look it names resolved), or null. */
export function presetLook(p) {
  if (typeof p?.look !== 'string' || !/^[0-9a-f]{74}([0-9a-f]{2})?$/i.test(p.look)) return null;
  try {
    return decodeLook(Uint8Array.from(p.look.match(/../g).map((x) => parseInt(x, 16))));
  } catch {
    return null;
  }
}

/** A race (`Appearance.Set(Of().WithPreset(race))`): the preset and every look it sets, the body parts and places
 *  cleared (the preset's own come with it), the body size kept; then the split. {look, layer}, or null when the preset's look is not
 *  known. */
export function pickRace(look, layer, preset, catalog, mods) {
  const p = presetLook(preset);
  if (!p) return null;
  const want = { ...lookOf(look, layer), preset: preset.id >>> 0, parts: null, places: null };
  for (const f of ['body', 'voice', 'hair', 'beard', 'hairColor', 'beardColor', 'skin', 'eyeBrows', 'eyes']) want[f] = p[f];
  return split(want, look, catalog, mods);
}
