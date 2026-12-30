// SPDX-License-Identifier: MIT
// Kiln: a character's look in its save. The first bytes of the `player_character` block are the game's appearance
// (Kiln.Visuals CharacterLook is the reference; docs/kiln/services/appearance.md "The byte forms"): u8 body type (0
// female, 1 male), then u32 voice, preset, hairstyle item, beard item, hair colour, beard colour, skin colour, eyebrow
// colour, eye colour (little-endian ids, 0: none), then u8 new proportions: 38 bytes, 37 before character revision 5
// (no proportions byte). Kiln's look layer (mods' looks the game's bytes cannot hold) is not in the save: it is the
// character's carried data, `mods["kiln-looks"].look` of kiln/data/characters/<id>.json, an object of the unsigned
// fields Preset, Voice, Hair, Beard, HairColor, BeardColor, Skin, EyeBrows, Eyes (0: the game's field shows), Body (a
// body type other than 0 and 1; null: the game's), Parts (custom body parts, written only when there are some: a
// BodyPartSlot name -> its item, 0 hides the slot) and Places (the parts in mods' places, written only when there are
// some: a place's full name -> {part: its item, colors: three 0xRRGGBB or null}; Kiln 0.2.0-dev.33.34). A field this
// editor doesn't know (Regions, what a mod's code hides of the body) stays as it is.
// crates/kiln-manage/src/saves/editor_look.rs is the same codec.
import { Buffer } from 'buffer';

export const LOOK_SIZE = 38;
export const OLD_LOOK_SIZE = 37;
/** The u32 fields in byte order (after the body byte). */
export const ID_FIELDS = ['voice', 'preset', 'hair', 'beard', 'hairColor', 'beardColor', 'skin', 'eyeBrows', 'eyes'];
/** Every field a picker changes, in the order the editor shows them. */
export const LOOK_FIELDS = ['body', ...ID_FIELDS];
/** The look layer's JSON names (Kiln.Visuals LookOverlayValue, serialized by Kiln.Saves with default options). */
export const LAYER_NAMES = { body: 'Body', preset: 'Preset', voice: 'Voice', hair: 'Hair', beard: 'Beard', hairColor: 'HairColor',
  beardColor: 'BeardColor', skin: 'Skin', eyeBrows: 'EyeBrows', eyes: 'Eyes' };

/** The appearance's size in a `player_character` block of this revision. */
export const lookSize = (version) => (version >= 5 ? LOOK_SIZE : OLD_LOOK_SIZE);

const u32 = (v, name) => {
  if (!Number.isSafeInteger(v) || v < 0 || v > 0xffffffff) throw new Error(`Invalid look ${name}`);
  return v;
};

/** The look in 38 (or 37) bytes. */
export function decodeLook(bytes) {
  const b = Buffer.from(bytes);
  if (b.length !== LOOK_SIZE && b.length !== OLD_LOOK_SIZE) throw new Error('A look is 37 or 38 bytes');
  const look = { body: b[0] };
  ID_FIELDS.forEach((f, i) => { look[f] = b.readUInt32LE(1 + 4 * i); });
  look.newProportions = b.length === LOOK_SIZE ? b[37] !== 0 : false;
  return look;
}

/** The look's bytes: 38, or the 37 of a character before revision 5 (no proportions byte). */
export function encodeLook(look, size = LOOK_SIZE) {
  if (size !== LOOK_SIZE && size !== OLD_LOOK_SIZE) throw new Error('A look is 37 or 38 bytes');
  if (!Number.isInteger(look?.body) || look.body < 0 || look.body > 255) throw new Error('Invalid look body');
  const b = Buffer.alloc(size);
  b[0] = look.body;
  ID_FIELDS.forEach((f, i) => b.writeUInt32LE(u32(look[f], f), 1 + 4 * i));
  if (size === LOOK_SIZE) b[37] = look.newProportions ? 1 : 0;
  return b;
}

/** The look at the start of a `player_character` payload of revision `version`. */
export function readLook(payload, version) {
  const n = lookSize(version);
  if (!payload || payload.length < n) throw new Error('Truncated character record');
  return decodeLook(Buffer.from(payload).subarray(0, n));
}

/** The payload with `look` in its first bytes; every other byte stays as it was (the length never changes). */
export function writeLook(payload, version, look) {
  const n = lookSize(version);
  const out = Buffer.from(payload);
  if (out.length < n) throw new Error('Truncated character record');
  encodeLook(look, n).copy(out, 0);
  return out;
}

/** The fields (LOOK_FIELDS, plus newProportions) in which two looks differ. */
export function changedFields(a, b) {
  return [...LOOK_FIELDS, 'newProportions'].filter((f) => (a?.[f] ?? null) !== (b?.[f] ?? null));
}
export const sameLook = (a, b) => changedFields(a, b).length === 0;

// ---- the look layer ----

const layerNumber = (v) => (Number.isSafeInteger(v) && v >= 0 && v <= 0xffffffff ? v : null);

/** The layer from the sidecar's `mods["kiln-looks"].look` value: {body: number | null, preset, voice, ...: number (0:
 *  the game's), shape: the body size or null, parts: {slot: item} or null, places: {name: {part, colors}} or null},
 *  member names read in any case (a place's name as it is). null: no layer
 *  (absent, or nothing set). Throws on a value Kiln would not read. */
export function readLayer(value) {
  if (value == null) return null;
  if (typeof value !== 'object' || Array.isArray(value)) throw new Error('Invalid Kiln look layer');
  const by = new Map(Object.entries(value).map(([k, v]) => [k.toLowerCase(), v]));
  const layer = { body: null, shape: readShape(by.get('shape')), parts: readParts(by.get('parts')), places: readPlaces(by.get('places')) };
  const body = by.get('body');
  if (body != null) {
    if (!Number.isInteger(body) || body < 0 || body > 255) throw new Error('Invalid Kiln look layer');
    layer.body = body;
  }
  for (const f of ID_FIELDS) {
    const v = by.get(LAYER_NAMES[f].toLowerCase()) ?? 0;
    if (layerNumber(v) === null) throw new Error('Invalid Kiln look layer');
    layer[f] = v;
  }
  return layerEmpty(layer) ? null : layer;
}

/** The layer's custom body parts ({slot: item}, 0 hides the slot); null when it has none. */
function readParts(value) {
  if (value == null) return null;
  if (typeof value !== 'object' || Array.isArray(value)) throw new Error('Invalid Kiln look layer');
  const parts = {};
  for (const [slot, item] of Object.entries(value)) {
    if (layerNumber(item) === null) throw new Error('Invalid Kiln look layer');
    parts[slot] = item;
  }
  return Object.keys(parts).length ? parts : null;
}

/** The layer's `Places` as stored: {full place name: {part, colors: [0xRRGGBB | null, ...] | null, ...members a newer
 *  Kiln adds, kept}}; null when none. */
function readPlaces(value) {
  if (value == null) return null;
  if (typeof value !== 'object' || Array.isArray(value)) throw new Error('Invalid Kiln look layer');
  const places = Object.entries(value).map(([name, entry]) => {
    if (entry == null || typeof entry !== 'object' || Array.isArray(entry)) throw new Error('Invalid Kiln look layer');
    let part = 0, colors = null;
    const rest = {};
    for (const [k, v] of Object.entries(entry)) {
      if (k.toLowerCase() === 'part') {
        if (layerNumber(v) === null) throw new Error('Invalid Kiln look layer');
        part = v;
      } else if (k.toLowerCase() === 'colors') {
        if (v == null) continue;
        if (!Array.isArray(v) || v.some((c) => c != null && layerNumber(c) === null)) throw new Error('Invalid Kiln look layer');
        colors = placeColors(v);
      } else rest[k] = v;
    }
    return [name, { ...rest, part, colors }];
  });
  return places.length ? Object.fromEntries(places) : null;
}

/** A place's colours as the layer holds them: at least three, null where the part takes the character's own; null when
 *  none is set. */
export const placeColors = (colors) => (colors?.some((c) => c != null)
  ? Array.from({ length: Math.max(3, colors.length) }, (_, i) => colors[i] ?? null) : null);

/** One place's entry as Kiln writes it. */
const placeJson = ({ part, colors, ...rest }) => ({ part, ...(placeColors(colors) ? { colors: placeColors(colors) } : {}), ...rest });

/** Kiln.Visuals LookShapeValue's members, in order (Height 1 is the game's; the others follow it when null). */
export const SHAPE_FACTORS = ['Height', 'Width', 'Labels', 'Colliders', 'Step', 'Camera'];

/** The layer's `Shape` as stored: {Height, Width, Labels, Colliders, Step, Camera: number | null, ...members a newer Kiln
 *  adds, kept}; null when none. Throws on one Kiln would not read (as kiln_manage's LookShape::read). */
function readShape(value) {
  if (value == null) return null;
  if (typeof value !== 'object' || Array.isArray(value)) throw new Error('Invalid Kiln look layer');
  const out = {};
  for (const [k, v] of Object.entries(value)) {
    const known = SHAPE_FACTORS.find((f) => f.toLowerCase() === k.toLowerCase());
    if (!known) { out[k] = v; continue; }
    if (v != null && (typeof v !== 'number' || !Number.isFinite(v))) throw new Error('Invalid Kiln look layer');
    out[known] = v ?? null;
  }
  out.Height ??= 1;
  for (const f of SHAPE_FACTORS) out[f] ??= null;
  return out;
}

/** The regions of the body a mod's code hides on this character (the layer's `Regions`, full names; the editor only
 *  keeps them). */
export function layerRegions(value) {
  if (value == null || typeof value !== 'object' || Array.isArray(value)) return [];
  const found = Object.entries(value).find(([k]) => k.toLowerCase() === 'regions')?.[1];
  return Array.isArray(found) ? found.filter((name) => typeof name === 'string') : [];
}

/** The body size a stored `Shape` draws, as Kiln.Visuals' LookShapeValue.ToShape reads it: {height, width, labels,
 *  colliders, step, camera}, a height that isn't finite and above 0 read as 1, any other factor missing or not finite and
 *  above 0 following `height`; null for none or every factor 1 (the game's size). */
export function shapeOf(shape) {
  if (shape == null || typeof shape !== 'object' || Array.isArray(shape)) return null;
  const f = new Map(Object.entries(shape).map(([k, v]) => [k.toLowerCase(), v]));
  const ok = (v) => typeof v === 'number' && Number.isFinite(v) && v > 0;
  const height = ok(f.get('height')) ? f.get('height') : 1;
  const out = { height };
  for (const k of ['width', 'labels', 'colliders', 'step', 'camera']) out[k] = ok(f.get(k)) ? f.get(k) : height;
  return Object.values(out).every((v) => v === 1) ? null : out;
}

/** The body size of a sidecar's layer value (`mods["kiln-looks"].look`), as [`shapeOf`]. */
export function layerShape(value) {
  if (value == null || typeof value !== 'object' || Array.isArray(value)) return null;
  return shapeOf(Object.entries(value).find(([k]) => k.toLowerCase() === 'shape')?.[1]);
}

/** The layer with its body size's height and width set (`width` null: it follows the height), the other factors as they
 *  are; `size` null takes the size out (the game's normal size). A size that draws as the game's is none. null when the
 *  layer is left empty. */
export function withShape(layer, size) {
  const base = layer ?? noLayer();
  let shape = null;
  if (size) {
    shape = { ...(layer?.shape ?? Object.fromEntries(SHAPE_FACTORS.map((f) => [f, null]))), Height: size.height ?? 1, Width: size.width ?? null };
    if (!shapeOf(shape)) shape = null;
  }
  const out = { ...base, shape };
  return layerEmpty(out) ? null : out;
}

/** The custom body parts the layer sets: [slot, item] (item 0: the slot is hidden). */
export const layerParts = (layer) => Object.entries(layer?.parts ?? {});

/** The parts in mods' places: [full place name, {part, colors}]. */
export const layerPlaces = (layer) => Object.entries(layer?.places ?? {});

/** Nothing set: the game's look shows whole. */
export const layerEmpty = (layer) => !layer || (layer.body == null && ID_FIELDS.every((f) => !layer[f]) && !layer.shape
  && layerParts(layer).length === 0 && layerPlaces(layer).length === 0);

const noLayer = () => ({ body: null, shape: null, parts: null, places: null, ...Object.fromEntries(ID_FIELDS.map((f) => [f, 0])) });

/** The fields the layer sets (shown over the game's bytes in game). */
export const layerFields = (layer) => (layer ? LOOK_FIELDS.filter((f) => (f === 'body' ? layer.body != null : !!layer[f])) : []);

/** The layer as Kiln writes it (Kiln.Visuals LookOverlayValue: every field, Body null when unset, Shape, Parts and
 *  Places only when set). */
export function layerJson(layer) {
  const out = { [LAYER_NAMES.body]: layer?.body ?? null };
  for (const f of ID_FIELDS) out[LAYER_NAMES[f]] = layer?.[f] ?? 0;
  if (layer?.shape) out.Shape = { ...layer.shape };
  if (layerParts(layer).length) out.Parts = { ...layer.parts };
  if (layerPlaces(layer).length) out.Places = Object.fromEntries(layerPlaces(layer).map(([name, v]) => [name, placeJson(v)]));
  return out;
}

/** The look a Kiln client draws: the layer's set fields over the game's. */
export function overLook(look, layer) {
  if (!look || layerEmpty(layer)) return look;
  const out = { ...look };
  if (layer.body != null) out.body = layer.body;
  for (const f of ID_FIELDS) if (layer[f]) out[f] = layer[f];
  return out;
}

/** The layer without `fields` (a field the player picked a game look for no longer comes from a mod; 'shape', 'parts'
 *  and 'places' too); null when empty. */
export function clearLayer(layer, fields) {
  if (!layer) return null;
  const out = { ...layer };
  for (const f of fields) {
    if (f === 'body') out.body = null;
    else if (f === 'shape') out.shape = null;
    else if (f === 'parts') out.parts = null;
    else if (f === 'places') out.places = null;
    else if (ID_FIELDS.includes(f)) out[f] = 0;
  }
  return layerEmpty(out) ? null : out;
}

/** The layer with the body part in `slot` (Kiln.Visuals BodyPartSlot) set to `item` (0 hides the slot; null takes the
 *  slot out: the game's part shows); null when the layer is left empty. */
export function withPart(layer, slot, item) {
  const parts = Object.fromEntries(layerParts(layer).filter(([s]) => s.toLowerCase() !== String(slot).toLowerCase()));
  if (item != null) parts[slot] = item >>> 0;
  const base = layer ?? noLayer();
  const out = { ...base, parts: Object.keys(parts).length ? parts : null };
  return layerEmpty(out) ? null : out;
}

/** The layer with `part` in the place `name` (a mod's "mod:place") in `colors` (left out: the ones the place had); `part`
 *  null or 0 takes the place out: nothing is worn there. null when the layer is left empty. */
export function withPlace(layer, name, part, colors) {
  const places = { ...(layer?.places ?? {}) };
  const had = places[name];
  if (!part) delete places[name];
  // another part doesn't keep what a newer Kiln said about the old one; the colours stay with the place
  else places[name] = { ...(had?.part === part ? had : {}), part: part >>> 0, colors: placeColors(colors === undefined ? had?.colors : colors) };
  const base = layer ?? noLayer();
  const out = { ...base, places: Object.keys(places).length ? places : null };
  return layerEmpty(out) ? null : out;
}

const shapeKey = (s) => (s ? JSON.stringify(SHAPE_FACTORS.map((f) => s[f] ?? null).concat(Object.entries(s).filter(([k]) => !SHAPE_FACTORS.includes(k)))) : null);

export function sameLayer(a, b) {
  if (layerEmpty(a) || layerEmpty(b)) return layerEmpty(a) === layerEmpty(b);
  const pa = layerParts(a), pb = new Map(layerParts(b));
  return LOOK_FIELDS.every((f) => (a[f] ?? null) === (b[f] ?? null)) && shapeKey(a.shape) === shapeKey(b.shape)
    && pa.length === pb.size && pa.every(([s, v]) => pb.get(s) === v) && placesKey(a) === placesKey(b);
}

const placesKey = (layer) => JSON.stringify(layerPlaces(layer).map(([name, v]) => [name, placeJson(v)]).sort(([x], [y]) => (x < y ? -1 : 1)));
