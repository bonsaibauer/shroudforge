import { fetchArtwork } from '../native-art.jsx';
// SPDX-License-Identifier: MIT
// A character look -> what the character preview draws (route A of dev33/out/char-preview-study/REPORT.md; lane
// char3d-parts): the models of each slot as the game chooses them, their morphs, the colours and the body size. Plain data
// in, plain data out (LookViewport.jsx puts the result in its scene as `model`); the renderer (char3d-renderer) loads
// the meshes, textures and gradients the result names from the character art (char3d-art's index).
//
// The game's rules, as read (docs/re/building.md 3.2-3.4, docs/re/character-editor-body.md 2.1-2.2):
//  - Slots: keen::VisualEquippedItems, BodyPart_* 0..14 then Armour_* 15..19 (rings, shield and the main hand are never
//    drawn in the creator). Body parts come from the preset (head, neck .. feet), the hair and beard from the look.
//  - The CREATOR look (owner decision 4, 12-19): the bare body and the preset's starter clothes (its armourHead ..
//    armourFeet), never the gear a save's character wears.
//  - Masks: the blend mask is Female for a female body plus the OR of every worn item's `blendShapeMask` (the head raises
//    its jaw, JawNN); the hide mask is the OR of every worn item's `hideMask`: a hidden slot is not drawn.
//  - Model (client 0xe8fe00): the first `visualModels` entry whose mask equals (blend mask & the slot's mask), else
//    `visualModel`; an entry or item without a model draws nothing there, as in the game. Slot masks: the index's
//    `partSlots` (`mask`, plus Shield when the entry has `shield: true` and the item does not hide the shield; `hide`, the
//    hide name that skips the slot, null for never), else the client's table: hair Female|Hat|Hood, beard Female|Jaw01..16,
//    upper body Female|Tight|ArmsTight01 (+Shield), arms Female (+Shield), lower body Female|NoArmor|LegsBeltTight|
//    LegsFeetTight|LegsFeetTight01, every other slot Female.
//  - Morphs: the raised flags of the slot's mask the model has a blend shape for, in BlendShapeFlags order, weight 1, at
//    most 4 (0x383700, 0x1161ae). Kiln's cook warns about a morph target outside its slot's mask for the same reason.
//  - Colours (docs/re/character-editor-body.md R3, client 0x38e520): ONE set of skin, eyebrow and eye colours per
//    character, on the body slots 0..14 only (hair and beard included); the other slots, the starter clothes, take the
//    item's own colours (a part's `tint`: 'body' | 'item'). Skin, eyebrow and eye take the look's colour, or the preset's
//    when the look's is 0 (`AppearancePrefix`); the instance gets the colour registry's RGBA8 (study 3.5: the colour as
//    bytes, linear reading). Hair and beard: a non-zero colour id draws through that colour's 256x1 gradient
//    (`GradientLookup`); 0 draws none.
//  - Mod looks (Kiln's look layer; Kiln.Visuals AppearanceRuntime.EntryFor, char-3-looks): a mod skin, eyebrow or eye
//    colour is drawn exactly (a recolour: its "#rrggbb" bytes, ColorsData.Keen); a mod hair or beard colour is drawn AS THE
//    GAME DRAWS IT TODAY (owner decision 3), through a game colour's gradient: a hair or beard kind colour's Base, else
//    (and for a colour of any other kind) the game's hair colour with a gradient nearest to it (ModLooks.BaseOf,
//    CharacterCatalog.Nearest: redmean, ties to the earlier in the creator's list). A mod hairstyle, beard or body part is
//    its glTF (WornLook.Model, its female file and fit variants) or the game item it is `Like`. A mod look this launcher can't find (mod not installed,
//    no glTF, unknown id) falls back to what the game's own bytes hold (`base`), then the preset's: never a blank slot.
//  - Parts in mods' places (Kiln's look layer `Places`, 0.2.0-dev.33.34; native kiln.visuals draws them beside the game's):
//    of the part's models, the one with the most fits, all of them raised (then the one with Female, then the lowest
//    number); they hear every fit, and their `hides` and `fits` join the character's. Their colours are the part's three,
//    else the character's skin, eyebrow and eye colour. What clothes and gear do to them (`hiddenWith`, `hiddenBy`, Hat
//    and Hood) is the save's equipment's business, so the preview draws the part that is picked; `hiddenFor` a body fit
//    (Female, a jaw) is applied.
//  - Body size (Kiln's look layer `Shape`): draw height on every axis and keep width in the look (the game draws the width
//    from 0.2.0-dev.33.34; this preview doesn't, and the size tiles say so).
// Match body_factor.h for an ordinary unit model. Keep the saved height even when the game
// cannot represent its squared length as a normal float.
export function drawnHeight(height) {
  const squared = Math.fround(height) ** 2;
  return height > 0 && squared >= 2 ** -126 && Number.isFinite(Math.fround(squared)) ? height : 1;
}

/** keen::BlendShapeFlags, in the game's order (tools/kfc/kfc/mesh.py BLEND_SHAPES). */
export const JAWS = Array.from({ length: 16 }, (_, i) => `Jaw${String(i + 1).padStart(2, '0')}`);
export const BLEND_FLAGS = ['Female', 'Hat', 'Hood', ...JAWS, 'NoArmor', 'Shield', 'Tight', 'ArmsTight01', 'LegsBeltTight',
  'LegsFeetTight', 'LegsFeetTight01'];
const FLAG_ORDER = new Map(BLEND_FLAGS.map((f, i) => [f, i]));
/** The most blend shapes one model instance takes. */
export const MAX_MORPHS = 4;

/** keen::VisualEquippedItems 0..19 (the slots a creator look fills), with their hide mask names. */
export const SLOTS = ['head', 'hair', 'eyeBrow', 'beard', 'neck', 'collar', 'chest', 'waist', 'crotch', 'upperArms', 'lowerArms',
  'hands', 'upperLegs', 'lowerLegs', 'feet', 'armourHead', 'armourUpperBody', 'armourArms', 'armourLowerBody', 'armourFeet'];
export const HIDE_NAME = Object.fromEntries(SLOTS.map((s) => [s, s.startsWith('armour')
  ? `Armour_${s.slice(6)}` : `BodyPart_${s[0].toUpperCase()}${s.slice(1)}`]));
/** The body parts a preset names (CharacterPreset.references: head, neck .. feet) and its starter clothes. */
export const BODY_SLOTS = ['head', 'neck', 'collar', 'chest', 'waist', 'crotch', 'upperArms', 'lowerArms', 'hands', 'upperLegs',
  'lowerLegs', 'feet'];
export const STARTER_SLOTS = ['armourHead', 'armourUpperBody', 'armourArms', 'armourLowerBody', 'armourFeet'];
/** Kiln's BodyPartSlot (a look layer's `Parts` key, any case) -> the slot. */
const PART_SLOT = Object.fromEntries(SLOTS.filter((s) => !s.startsWith('armour')).map((s) => [s.toLowerCase(), s]));
/** Whether a slot is a body slot (BodyPart_* 0..14: the character's skin, eyebrow and eye colours) or not (the item's). */
export const isBodySlot = (slot) => SLOTS.includes(slot) && !slot.startsWith('armour');
/** The tint colours (one RGBA8 each on every body slot) and the gradient colours (hair, beard). */
export const TINTS = ['skin', 'eyeBrows', 'eyes'];
export const GRADIENTS = { hair: 'hairColor', beard: 'beardColor' };

/** The slot's mask (docs/re/building.md 3.2 step 3). `hides`: the item's own hide names. `table`: the index's `partSlots`
 *  (readIndex `slots`: part -> {mask, shield, hide}); a slot it does not list (or no table) takes the client's own. */
export function slotMask(slot, hides = [], table = null) {
  const shield = (hides ?? []).includes('Shield') ? [] : ['Shield'];
  const t = table?.get(slot);
  if (t) return t.shield ? [...t.mask, ...shield] : [...t.mask];
  switch (slot) {
    case 'hair': return ['Female', 'Hat', 'Hood'];
    case 'beard': return ['Female', ...JAWS];
    case 'armourUpperBody': return ['Female', 'Tight', 'ArmsTight01', ...shield];
    case 'armourArms': return ['Female', ...shield];
    case 'armourLowerBody': return ['Female', 'NoArmor', 'LegsBeltTight', 'LegsFeetTight', 'LegsFeetTight01'];
    default: return ['Female'];
  }
}

const byFlag = (a, b) => (FLAG_ORDER.get(a) ?? 1e3) - (FLAG_ORDER.get(b) ?? 1e3) || (a < b ? -1 : a > b ? 1 : 0);
const sameSet = (a, b) => a.length === b.length && a.every((x) => b.includes(x));

/** The model a slot draws: the first `visualModels` entry whose mask is (blend mask & slot mask), else `visualModel`;
 *  null when that entry or the item has none (the game draws nothing there: the entry still wins over `visualModel`). */
export function chooseModel(item, slot, blend, table = null) {
  const have = slotMask(slot, item.hideMask, table).filter((f) => blend.has(f));
  for (const e of item.visualModels ?? []) if (sameSet(have, e.mask ?? [])) return e.model ?? null;
  return item.visualModel ?? null;
}

/** The blend shapes a slot's model takes: the raised flags of its slot's mask it has a shape for, at most four. */
export function morphsOf(shapes, slot, blend, hides = [], table = null) {
  const has = new Set(shapes ?? []);
  return slotMask(slot, hides, table).filter((f) => blend.has(f) && has.has(f)).sort(byFlag).slice(0, MAX_MORPHS);
}

// ---- ids ----

/** FNV-1a-32 of a GUID's 16 bytes as stored (.NET order): the game's id of an item, preset or colour. 0 for none. */
export function guidId(guid) {
  const hex = String(guid ?? '').replace(/-/g, '').toLowerCase();
  if (!/^[0-9a-f]{32}$/.test(hex) || /^0+$/.test(hex)) return 0;
  const b = hex.match(/../g).map((x) => parseInt(x, 16));
  const order = [3, 2, 1, 0, 5, 4, 7, 6, 8, 9, 10, 11, 12, 13, 14, 15];
  let h = 0x811c9dc5;
  for (const i of order) h = Math.imul(h ^ b[i], 0x01000193) >>> 0;
  return h >>> 0;
}

/** An id as the files write it: a number, "0x8dda1c5c", "8dda1c5c" or a GUID; 0 for none, null when unreadable. */
export function idOf(v) {
  if (v == null || v === '') return 0;
  if (typeof v === 'number') return Number.isInteger(v) && v >= 0 && v <= 0xffffffff ? v >>> 0 : null;
  const s = String(v).trim();
  if (/^(0x)?[0-9a-f]{1,8}$/i.test(s)) return parseInt(s.replace(/^0x/i, ''), 16) >>> 0;
  if (/^[0-9a-f]{8}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{12}$/i.test(s)) return guidId(s);
  return null;
}
export const hex8 = (n) => (n >>> 0).toString(16).padStart(8, '0');

const list = (v) => (Array.isArray(v) ? v : v && typeof v === 'object'
  ? Object.entries(v).filter(([, x]) => x && typeof x === 'object').map(([k, x]) => ({ key: k, ...x })) : []);
const names = (v) => (Array.isArray(v) ? v.filter((x) => typeof x === 'string') : []);
const rgbBytes = (c) => {
  if (typeof c === 'string' && /^#?[0-9a-f]{6}$/i.test(c)) {
    const n = parseInt(c.replace('#', ''), 16);
    return [n >> 16, (n >> 8) & 255, n & 255];
  }
  return null;
};
const toHex = (b) => (b ? `#${b.map((v) => v.toString(16).padStart(2, '0')).join('')}` : null);
const byte = (x) => Number.isInteger(x) && x >= 0 && x <= 255;
/** An item's own colours (FORMAT.md `items[].tints`: three [r, g, b] byte triples, slot colours 0..2), or null when the
 *  item sets none (or they are unreadable: drawn untinted, as the game draws an item without colours). */
export const itemTints = (v) => (Array.isArray(v) && v.length === 3 && v.every((c) => Array.isArray(c) && c.length >= 3 && c.slice(0, 3).every(byte))
  ? v.map((c) => c.slice(0, 3)) : null);
const clamp01 = (x) => Math.min(1, Math.max(0, Number(x) || 0));

// ---- the character art's index (char3d-art FORMAT.md, format 1: dev33/out/char3d-art/FORMAT.md section 3) ----

/**
 * The character art's `index.json`, read into the lookups `resolveModel` uses. FORMAT.md's form, and tolerant of the
 * spike's (tools/charpreview): lists or maps keyed by id, ids as numbers, hex or GUIDs. Unreadable entries are left out (a
 * look that names one falls back).
 *   presets  [{id | presetId | guid, number | n, gender: 'male'|'female' | body: 0|1, parts | references: {head, hair,
 *             beard, neck .. feet, armourHead .. armourFeet: itemId}, colors: {skin, hair, beard, eyes, eyebrows: colorId}
 *             | <x>ColorPresetId}]
 *   items    {itemId: {guid, name, slot, visualModel, visualModels: [{mask: [flag], model}], hideMask: [name],
 *             blendShapeMask: [flag], tints: [[r, g, b] x 3] | null}}  (or a list with `id`, or each item's fields under
 *             `equipment`)
 *   models   {modelId: {guid, name, file, blendShapes: [flag name], ...}}: the renderer reads the rest itself
 *   colors   {colorId: {kinds: [list], tint: [r,g,b] bytes, color: [r,g,b] floats | {red, green, blue, intensity}, ui:
 *             [r,g,b] (0..1, sRGB) | swatch: '#rrggbb', gradient: {file} | file | colorGradient (a GUID, the study's) | null}}
 *   lists    {skin, hair, eyes, eyebrows, hairstyles, beards: [id]}: the creator's lists in its order
 *   partSlots [{part, hide: name | null, mask: [flag], shield: bool}]: the slots' masks (FORMAT.md rule 3); the spike's
 *             index has none (the client's table then)
 */
export function readIndex(raw) {
  if (!raw || typeof raw !== 'object') return null;
  const items = new Map(), byName = new Map(), models = new Map(), colors = new Map(), presets = new Map();
  const modelKey = (m) => {
    const k = m == null ? '' : String(typeof m === 'object' ? m.key ?? m.guid ?? m.id ?? '' : m).trim().toLowerCase();
    return k && !/^0{8}-?0{4}-?0{4}-?0{4}-?0{12}$/.test(k) ? k : null;
  };
  for (const m of list(raw.models)) {
    const key = modelKey(m);
    if (!key) continue;
    models.set(key, { key, name: m.name ?? m.debugName ?? null, blendShapes: names(m.blendShapes) });
  }
  for (const r of list(raw.items)) {
    const id = idOf(r.id ?? r.key ?? r.guid);
    if (!id) continue;
    const eq = r.equipment ?? r;
    const it = { id, name: r.name ?? r.debugName ?? null, slot: r.slot ?? eq.slot ?? null, visualModel: modelKey(eq.visualModel),
      // an entry without a model (null, a zero GUID) stays: when its mask matches, the game draws nothing in the slot
      visualModels: list(eq.visualModels).map((e) => ({ mask: names(e.mask), model: modelKey(e.model) })),
      hideMask: names(eq.hideMask), blendShapeMask: names(eq.blendShapeMask), tints: itemTints(r.tints ?? eq.tints) };
    items.set(id, it);
    if (it.name) byName.set(it.name.toLowerCase(), it);
  }
  for (const c of list(raw.colors ?? raw.colours)) {
    const id = idOf(c.id ?? c.colorPresetId?.value ?? c.colorPresetId ?? c.key);
    if (!id) continue;
    let linear = Array.isArray(c.linear) ? c.linear.map(Number) : Array.isArray(c.color) ? c.color.map(Number) : null;
    if (!linear && c.color && typeof c.color === 'object') {
      const k = Number(c.color.intensity ?? 1) || 1;
      linear = [c.color.red, c.color.green, c.color.blue].map((x) => Number(x) * k);
    }
    if (linear && (linear.length < 3 || !linear.every(Number.isFinite))) linear = null;
    // the instance's bytes (FORMAT.md `tint`: round(clamp(color, 0, 1) x 255)); the spike's index has the floats only
    const tint = Array.isArray(c.tint) && c.tint.length >= 3 && c.tint.slice(0, 3).every((x) => Number.isInteger(x) && x >= 0 && x <= 255)
      ? c.tint.slice(0, 3) : linear ? linear.slice(0, 3).map((x) => Math.round(clamp01(x) * 255)) : null;
    const ui = Array.isArray(c.ui) ? c.ui.map((x) => Math.round(clamp01(x) * 255))
      : c.uiDisplayColor ? ['red', 'green', 'blue'].map((k) => Math.round(clamp01(c.uiDisplayColor[k]) * 255)) : rgbBytes(c.swatch);
    const g = c.gradient && typeof c.gradient === 'object' ? c.gradient.file : c.gradient ?? c.gradientFile ?? c.colorGradient ?? null;
    const kinds = Array.isArray(c.kinds) ? names(c.kinds) : c.kind ?? c.list ? [String(c.kind ?? c.list)] : null;
    colors.set(id, { id, tint, swatch: ui, gradient: typeof g === 'string' && g && !/^0{8}-0{4}/.test(g) ? g : null, kinds });
  }
  // FORMAT.md's preset colour keys (skin, hair, beard, eyes, eyebrows), the spike's CharacterPreset field names
  const COLOR_KEYS = { skin: ['skin', 'skinColorPresetId'], hair: ['hair', 'hairColorPresetId'], beard: ['beard', 'beardColorPresetId'],
    eyes: ['eyes', 'eyeColorPresetId'], eyeBrows: ['eyebrows', 'eyeBrows', 'eyeBrowColorPresetId'] };
  for (const p of list(raw.presets)) {
    const id = idOf(p.id ?? p.presetId?.value ?? p.presetId ?? p.guid ?? p.key);
    if (!id) continue;
    const refs = p.references ?? p.parts ?? {};
    const parts = {};
    for (const s of [...BODY_SLOTS, 'hair', 'beard', 'eyeBrow', ...STARTER_SLOTS]) {
      const v = idOf(refs[s]);
      if (v) parts[s] = v;
    }
    const cols = {};
    for (const [k, [c, ...f]] of Object.entries(COLOR_KEYS)) {
      const v = p.colors?.[c] ?? f.map((x) => p.colors?.[x] ?? p[x]?.value ?? p[x]).find((x) => x != null);
      cols[k] = idOf(v) ?? 0;
    }
    const g = String(p.gender ?? '').toLowerCase();
    const body = p.body === 0 || p.body === 1 ? p.body : g === 'female' ? 0 : g === 'male' ? 1 : null;
    presets.set(id, { id, n: Number(p.number ?? p.n) || 0, body, parts, colors: cols });
  }
  const lists = {};
  for (const [k, v] of Object.entries(raw.lists && typeof raw.lists === 'object' ? raw.lists : {})) {
    if (Array.isArray(v)) lists[k] = v.map(idOf).filter((x) => x);
  }
  // the model-choice table: only a known slot with a mask; `hide` null = no hide name skips it
  const slots = new Map();
  for (const e of Array.isArray(raw.partSlots) ? raw.partSlots : []) {
    if (!e || !SLOTS.includes(e.part) || !Array.isArray(e.mask) || slots.has(e.part)) continue;
    slots.set(e.part, { mask: names(e.mask), shield: e.shield === true, hide: typeof e.hide === 'string' && e.hide ? e.hide : null });
  }
  const build = raw.game?.build ?? raw.build ?? raw.gameBuild ?? null;
  return { format: raw.format ?? null, build: build == null ? null : String(build), items, byName, models, colors, presets,
    lists, slots, views: raw.views ?? null, urls: null, raw };
}

// ---- mods' looks (installed mods; `kiln blocks` reports read by kiln-manage modded looks) ----

/**
 * Installed mods' looks, read into lookups by id and by block key ("mod:block"):
 *   items    [{id, key, mod, kind: 'hair'|'beard'|'part', slot?, like: game item name | null, model: entry | null,
 *             visualModels: [{mask: [fit], model: entry}], hides: [name], fits: [flag]}];
 *            a model entry: {gltf: url (served), morphs: [name], attach?: 'Head' | 'j17', bones? (weighted to bones of the
 *            mod's own), rig?: url (the bone set's model)} or {item: game item name}. An item also has `regions` (full names
 *            of the regions of the body it hides)
 *   placed   the parts in mods' places: an item without a kind and a slot, with `place` (the place's full name),
 *            `gradient` ('hair'|'beard'|null), `hiddenWith`, `hiddenBy`, `hiddenFor`
 *   places   [{key: 'mod:place', mod, name, description, unlock, enabled}] (read by full name, lower case)
 *   regions  [{key, mod, name, of}] (likewise)
 *   colors   [{id, key, mod, kind: 'skin'|'hair'|'beard'|'eyes'|'eyeBrows', color: '#rrggbb', tips?, base: id | null}]
 *   presets  [{id, key, mod, base: game preset id, parts: {BodyPart: game item name}}]
 * and what the save editor's pickers show (mod-looks.js): each look's `name` (items: `displayName`), `enabled` (the game
 * loads its mod), `unlock` (null: anyone may pick it), `preview` (a picture's url), a style's game `base` and its
 * `colors`, a preset's `group` and `look` (the 38 bytes as hex), and `mods` [{id, name, enabled, report, pending}].
 */
export function readModLooks(raw) {
  const out = { items: new Map(), colors: new Map(), presets: new Map(), keys: new Map(), mods: [], placed: new Map(),
    places: new Map(), regions: new Map() };
  if (!raw || typeof raw !== 'object') return out;
  const materialsMap = (v) => {
    if (!v || typeof v !== 'object' || Array.isArray(v)) return null;
    const m = {};
    for (const [k, val] of Object.entries(v)) {
      if (typeof val === 'string' && val.trim()) m[k] = val.trim();
    }
    return Object.keys(m).length ? m : null;
  };
  const entry = (m) => {
    if (!m) return null;
    if (typeof m === 'string') return m.startsWith('item:') ? { item: m.slice(5) } : null;
    if (typeof m.item === 'string') return { item: m.item.replace(/^item:/, '') };
    if (typeof m.gltf === 'string' && m.gltf) {
      const mats = materialsMap(m.materials);
      return { gltf: m.gltf, morphs: names(m.morphs), attach: m.attach ?? null, ...(mats ? { materials: mats } : {}),
        ...(m.bones ? { bones: true } : {}), ...(typeof m.rig === 'string' && m.rig ? { rig: m.rig } : {}) };
    }
    return null;
  };
  const add = (map, kind, e) => {
    map.set(e.id, e);
    if (e.key) out.keys.set(`${kind}:${e.key.toLowerCase()}`, e);
  };
  // what an item and a part in a place have alike
  const worn = (r, id) => ({ id, key: r.key ?? null, mod: r.mod ?? null, name: r.name ?? null,
    displayName: typeof r.displayName === 'string' ? r.displayName : null, enabled: r.enabled !== false,
    preview: typeof r.preview === 'string' ? r.preview : null,
    like: typeof r.like === 'string' ? r.like.replace(/^item:/, '') : null, model: entry(r.model),
    // a variant whose file this launcher could not copy keeps its place with no model: that fit falls back (never the
    // plain file, which the game would not draw there)
    visualModels: list(r.visualModels).map((v) => ({ mask: names(v.mask), model: entry(v.model) })),
    // left out: a look `Like` an item takes that item's (CosmeticCompiler.ApplyWorn); any other look has none
    hides: Array.isArray(r.hides) ? names(r.hides) : null, fits: Array.isArray(r.fits) ? names(r.fits) : null,
    regions: names(r.regions) });
  for (const r of list(raw.items)) {
    const id = idOf(r.id);
    if (!id) continue;
    const kind = r.kind === 'hair' || r.kind === 'beard' ? r.kind : 'part';
    add(out.items, 'item', { ...worn(r, id), kind, slot: r.slot ?? null, base: idOf(r.base) || 0,
      colors: list(r.colors).map(idOf).filter(Boolean), unlock: typeof r.unlock === 'string' ? r.unlock : null });
  }
  for (const r of list(raw.placed)) {
    const id = idOf(r.id);
    if (!id || typeof r.place !== 'string') continue;
    add(out.placed, 'placed', { ...worn(r, id), place: r.place,
      gradient: r.gradient === 'hair' || r.gradient === 'beard' ? r.gradient : null, hiddenWith: names(r.hiddenWith),
      hiddenBy: names(r.hiddenBy), hiddenFor: names(r.hiddenFor) });
  }
  for (const [map, from] of [[out.places, raw.places], [out.regions, raw.regions]]) {
    for (const r of list(from)) {
      if (typeof r.key !== 'string') continue;
      map.set(r.key.toLowerCase(), { key: r.key, mod: r.mod ?? null, name: typeof r.name === 'string' ? r.name : r.key,
        description: typeof r.description === 'string' ? r.description : null, of: typeof r.of === 'string' ? r.of : null,
        unlock: typeof r.unlock === 'string' ? r.unlock : null, enabled: r.enabled !== false });
    }
  }
  for (const c of list(raw.colors)) {
    const id = idOf(c.id);
    if (!id) continue;
    add(out.colors, 'color', { id, key: c.key ?? null, mod: c.mod ?? null, kind: c.kind ? c.kind[0].toLowerCase() + c.kind.slice(1) : null,
      color: rgbBytes(c.color), tips: rgbBytes(c.tips), base: idOf(c.base) || 0, hex: typeof c.color === 'string' ? c.color : null,
      name: typeof c.name === 'string' ? c.name : null, unlock: typeof c.unlock === 'string' ? c.unlock : null, enabled: c.enabled !== false });
  }
  for (const p of list(raw.presets)) {
    const id = idOf(p.id);
    if (!id) continue;
    add(out.presets, 'preset', { id, key: p.key ?? null, mod: p.mod ?? null, base: idOf(p.base) || 0, parts: p.parts ?? {},
      name: typeof p.name === 'string' ? p.name : null, group: typeof p.group === 'string' ? p.group : null,
      look: typeof p.look === 'string' ? p.look : null, unlock: typeof p.unlock === 'string' ? p.unlock : null,
      preview: typeof p.preview === 'string' ? p.preview : null, enabled: p.enabled !== false });
  }
  out.mods = list(raw.mods).filter((m) => typeof m?.id === 'string')
    .map((m) => ({ id: m.id, name: typeof m.name === 'string' ? m.name : m.id, enabled: m.enabled !== false, report: !!m.report, pending: !!m.pending }));
  return out;
}

// ---- the resolution ----

const NO_MODS = readModLooks(null);

/** Redmean distance (Kiln.Visuals CharacterCatalog.ColorDistance). */
export function colorDistance(a, b) {
  const rm = Math.trunc((a[0] + b[0]) / 2);
  const dr = a[0] - b[0], dg = a[1] - b[1], db = a[2] - b[2];
  return (512 + rm) * dr * dr + 1024 * dg * dg + (767 - rm) * db * db;
}

/**
 * What the preview draws for a look. `input` (LookViewport's scene):
 *   look   the look a Kiln client draws (the game's ids with Kiln's look layer over them)
 *   base   the game's own bytes under the layer (what a client without the mods draws; default `look`)
 *   mods   {field: value} the layer's mod looks: ids (a save) or "mod:block" names (a server profile)
 *   parts  {BodyPartSlot: item id | "mod:block" | game item name | 0 | "none"} or null
 *   places {place full name: {part: item id, colors: [0xRRGGBB | null] | null}} or null (a part in a place draws as the
 *          part `place:<name>`)
 *   shape  {height, width} or null
 * Returns {format, build, urls, gender, body, preset, mask, hidden, parts: [{slot, item, name, source, mod, gradient, tint,
 * tints? (a `tint: 'item'` part's own colours, three RGB byte triples; absent: untinted), model, morphs}], colors: {skin, eyeBrows, eyes: {id, source, bytes, linear, hex}; hair, beard: {id, source, gradient,
 * hex, mod}}, scale, shape, newProportions, fallbacks}; null without an index.
 */
export function resolveModel(input, index, modLooks = NO_MODS) {
  if (!index) return null;
  const mods = modLooks ?? NO_MODS;
  // the index's model-choice table (FORMAT.md partSlots); the client's own for a slot it does not list
  const table = index.slots?.size ? index.slots : null;
  const look = input?.look ?? {};
  const base = input?.base ?? look;
  const over = input?.mods ?? {};
  const fallbacks = [];
  const note = (what, why, detail = undefined) => fallbacks.push(detail === undefined ? { what, why } : { what, why, detail });
  // a field's value: the layer's (a mod's id or "mod:block") over the look's
  const valueOf = (f) => (over[f] != null && over[f] !== 0 ? over[f] : look[f]);
  const modBy = (kind, map, v) => (typeof v === 'string' ? mods.keys.get(`${kind}:${v.toLowerCase()}`) ?? null : map.get(v >>> 0) ?? null);

  // ---- body type ----
  let body = look.body;
  if (body !== 0 && body !== 1) {
    if (body != null) note('body', 'unknown', body);
    body = base.body === 0 || base.body === 1 ? base.body : null;
  }

  // ---- preset: a game preset, a mod preset's base, else the bytes', else the first of the body ----
  let preset = null, presetParts = {};
  const pv = valueOf('preset');
  if (typeof pv === 'number' && index.presets.has(pv >>> 0)) preset = index.presets.get(pv >>> 0);
  else if (pv != null && pv !== 0) {
    const m = modBy('preset', mods.presets, pv);
    if (m && index.presets.has(m.base)) {
      preset = index.presets.get(m.base);
      presetParts = m.parts ?? {};
    } else note('preset', m ? 'mod-base-unknown' : typeof pv === 'string' ? 'mod-missing' : 'unknown', typeof pv === 'string' ? pv : hex8(pv));
  }
  if (!preset && index.presets.has(base.preset >>> 0)) preset = index.presets.get(base.preset >>> 0);
  if (!preset) {
    const all = [...index.presets.values()];
    preset = all.find((p) => p.n > 0 && (body == null || p.body === body)) ?? all.find((p) => body == null || p.body === body) ?? all[0] ?? null;
    if (preset) note('preset', 'default', hex8(preset.id));
  }
  if (body == null) body = preset?.body ?? 1;
  const female = body === 0;

  // ---- the item of every slot: its candidates, best first (the first one that can be drawn is drawn) ----
  /** slot -> [{slot, it (index item, or a mod's), source, mod, gltf, variants}] */
  const chain = {};
  const gameItem = (id) => (typeof id === 'number' && id ? index.items.get(id >>> 0) ?? null : null);
  const gameItemNamed = (name) => (typeof name === 'string' ? index.byName.get(name.toLowerCase()) ?? null : null);
  const entry = (slot, it, source) => ({ slot, it, source });
  const ahead = (slot, e) => { chain[slot] = [e, ...(chain[slot] ?? []).filter((x) => x.it !== e.it)]; };
  for (const s of [...BODY_SLOTS, ...STARTER_SLOTS]) {
    const id = preset?.parts?.[s];
    const it = gameItem(id);
    if (it) chain[s] = [entry(s, it, 'preset')];
    else if (id) note(s, 'unknown', hex8(id));
  }
  // a mod preset's own body parts (CharacterPresetBlock.Parts: Head, Neck .. Feet by game item name), over its Base's
  for (const [part, name] of Object.entries(presetParts ?? {})) {
    const s = PART_SLOT[String(part).toLowerCase()];
    const it = gameItemNamed(name) ?? gameItem(idOf(name));
    if (s && it) ahead(s, entry(s, it, 'preset'));
    else if (s) note(s, 'unknown', name);
  }

  // a mod's style or part: its glTF, else the item it is like; null when this launcher has nothing to draw it with
  const modPart = (slot, m) => {
    const like = m.like ? gameItemNamed(m.like) : null;
    const plain = m.model?.gltf ? m.model : m.model?.item ? { item: m.model.item } : null;
    if (plain?.gltf) {
      return { slot, it: { id: m.id, name: m.name, visualModel: null, visualModels: [], hideMask: m.hides ?? [],
        blendShapeMask: m.fits ?? [] }, source: 'mod', mod: m.mod, gltf: plain, variants: m.visualModels, like };
    }
    const viaItem = plain?.item ? gameItemNamed(plain.item) : like;
    if (!viaItem) return null;
    // a look like a game item's takes that item's models, hides and fits unless it says its own
    return { slot, it: { ...viaItem, id: m.id, name: m.name ?? viaItem.name, hideMask: m.hides ?? viaItem.hideMask,
      blendShapeMask: m.fits ?? viaItem.blendShapeMask }, source: 'like', mod: m.mod, like: viaItem };
  };

  // hair and beard: the look's (a game style, a mod's), then what the game's bytes hold (a mod style's Base:
  // AppearanceRuntime.Split), then the preset's; 0 is the game's None (nothing in the slot), in the look or the bytes
  for (const [slot, field] of [['hair', 'hair'], ['beard', 'beard']]) {
    const v = valueOf(field);
    if (v === 0 || v == null) continue;
    const list = [];
    const it = gameItem(typeof v === 'number' ? v : null);
    if (it) list.push(entry(slot, it, 'look'));
    else {
      const m = modBy('item', mods.items, v);
      const mp = m ? modPart(slot, m) : null;
      if (mp) list.push(mp);
      else note(slot, m ? 'mod-undrawable' : typeof v === 'string' ? 'mod-missing' : 'unknown', typeof v === 'string' ? v : hex8(v));
    }
    const b = base[field];
    if (b) {
      for (const x of [gameItem(b), gameItem(preset?.parts?.[slot])]) if (x && !list.some((e) => e.it === x)) list.push(entry(slot, x, 'fallback'));
    }
    if (list.length) chain[slot] = list;
  }

  // Kiln's body parts (the layer's Parts / a profile's parts), over the preset's: 0 or "none" hides the slot
  const hiddenByLayer = new Set();
  for (const [part, v] of Object.entries(input?.parts ?? {})) {
    const s = PART_SLOT[String(part).toLowerCase()];
    if (!s) { note(String(part), 'unknown-slot'); continue; }
    if (v === 0 || (typeof v === 'string' && /^none$/i.test(v.trim()))) { delete chain[s]; hiddenByLayer.add(s); continue; }
    const it = typeof v === 'number' ? gameItem(v) : gameItemNamed(v);
    if (it) { ahead(s, entry(s, it, 'part')); continue; }
    const m = modBy('item', mods.items, v);
    const mp = m ? modPart(s, m) : null;
    if (mp) { ahead(s, mp); continue; }
    note(s, m ? 'mod-undrawable' : typeof v === 'string' && v.includes(':') ? 'mod-missing' : 'unknown', typeof v === 'string' ? v : hex8(v));
  }

  // what one candidate draws with the masks raised: {model, morphs[, source]}, {model: null} (the game draws nothing
  // there either), or {why, detail} (this launcher can't draw it: the next candidate takes the slot)
  // On body slots 0..14, Kiln's visuals.body_masks extends morph targets and Jaw variants beyond Beard to every body slot
  // (EyeBrow, Head, Hair, Neck..Feet); vanilla items and non-Jaw mod variants stay under the slot's base mask.
  const bodySlotMask = (slot, hides) => {
    const base = slotMask(slot, hides, table);
    return isBodySlot(slot) ? [...new Set([...base, ...JAWS])] : base;
  };
  const modMorphsOf = (shapes, slot, blend, hides) => {
    const has = new Set(shapes ?? []);
    return bodySlotMask(slot, hides).filter((f) => blend.has(f) && has.has(f)).sort(byFlag).slice(0, MAX_MORPHS);
  };
  const drawOf = (w, slot, blend) => {
    if (w.gltf) {
      // a mod's own model: its variant for the raised fits (including JawNN on body slots when a variant names one),
      // else the base-mask variant, else the plain file
      const baseHave = slotMask(slot, w.it.hideMask, table).filter((f) => blend.has(f));
      const hasJawVariant = isBodySlot(slot) && slot !== 'beard'
        && (w.variants ?? []).some((e) => (e.mask ?? []).some((f) => JAWS.includes(f)));
      const have = hasJawVariant ? bodySlotMask(slot, w.it.hideMask).filter((f) => blend.has(f)) : baseHave;
      let v = (w.variants ?? []).find((e) => sameSet(have, e.mask));
      if (!v && hasJawVariant) v = (w.variants ?? []).find((e) => sameSet(baseHave, e.mask));
      const file = v ? v.model : w.gltf;
      if (file?.gltf) {
        return {
          model: { kind: 'gltf', url: file.gltf, attach: file.attach ?? null, ...(file.materials ? { materials: file.materials } : {}),
            ...(file.bones ? { bones: true } : {}), ...(file.rig ? { rig: file.rig } : {}) },
          morphs: modMorphsOf(file.morphs, slot, blend, w.it.hideMask),
        };
      }
      const viaItem = file?.item ? gameItemNamed(file.item) : null;
      const key = viaItem ? chooseModel(viaItem, slot, blend, table) : null;
      const m = key ? index.models.get(key) : null;
      if (m) return { source: 'like', model: { kind: 'game', key }, morphs: modMorphsOf(m.blendShapes, slot, blend, w.it.hideMask) };
      if (viaItem && !key) return { model: null };
      return { why: 'mod-undrawable', detail: w.it.name ?? hex8(w.it.id) };
    }
    const key = chooseModel(w.it, slot, blend, table);
    if (!key) return { model: null };
    const m = index.models.get(key);
    if (!m) return { why: 'model-missing', detail: key };
    const morphs = w.mod ? modMorphsOf(m.blendShapes, slot, blend, w.it.hideMask) : morphsOf(m.blendShapes, slot, blend, w.it.hideMask, table);
    return { model: { kind: 'game', key }, morphs };
  };

  // ---- the parts in mods' places (Kiln's Places): the part each names, when this launcher knows it for that place ----
  const inPlaces = [];
  for (const [place, worn] of Object.entries(input?.places ?? {})) {
    if (!worn?.part) continue;
    const slot = `place:${place}`;
    const m = mods.placed.get(worn.part >>> 0);
    if (!m || m.place.toLowerCase() !== place.toLowerCase()) { note(slot, m ? 'unknown' : 'mod-missing', hex8(worn.part)); continue; }
    // its models: the game item it is like, or takes its model from, else its own files
    const viaItem = gameItemNamed(m.model?.item ?? (m.model ? null : m.like));
    const like = m.like ? gameItemNamed(m.like) : null;
    if (!m.model?.gltf && !viaItem) { note(slot, 'mod-undrawable', m.name ?? hex8(m.id)); continue; }
    inPlaces.push({ slot, m, viaItem, colors: worn.colors ?? null,
      hideMask: m.hides ?? like?.hideMask ?? [], blendShapeMask: m.fits ?? like?.blendShapeMask ?? [] });
  }

  // ---- masks and models: again while a part gave way (its fallback may raise or hide other flags) ----
  let blend, parts, hidden;
  for (let changed = true; changed;) {
    changed = false;
    blend = new Set(female ? ['Female'] : []);
    const hide = new Set();
    for (const w of [...Object.values(chain).map((list) => list[0].it), ...inPlaces]) {
      for (const f of w.blendShapeMask ?? []) blend.add(f);
      for (const h of w.hideMask ?? []) hide.add(h);
    }
    parts = [];
    hidden = [...hiddenByLayer];
    for (const slot of SLOTS) {
      const list = chain[slot];
      if (!list) continue;
      const hideName = table?.has(slot) ? table.get(slot).hide : HIDE_NAME[slot];
      if (hideName && hide.has(hideName)) { hidden.push(slot); continue; }
      const w = list[0];
      const r = drawOf(w, slot, blend);
      if (r.why) {
        // each candidate given up is listed once; every pass drops one, so this ends
        note(slot, r.why, r.detail);
        list.shift();
        if (!list.length) delete chain[slot];
        changed = true;
        continue;
      }
      if (!r.model) continue;
      const body = isBodySlot(slot);
      // a worn item (the starter clothes) takes its own colours (FORMAT.md items[].tints); a mod's look like a game item
      // takes that item's (CosmeticCompiler.ApplyWorn keeps the item's colour setup); none: untinted
      const tints = body ? null : itemTints(w.it.tints) ?? (w.like ? itemTints(w.like.tints) : null);
      parts.push({ slot, item: w.it.id, name: w.it.name ?? null, source: r.source ?? w.source, mod: w.mod ?? null,
        gradient: slot === 'hair' ? 'hair' : slot === 'beard' ? 'beard' : null, tint: body ? 'body' : 'item',
        ...(tints ? { tints } : {}), model: r.model, morphs: r.morphs });
    }
  }

  // ---- colours ----
  const colors = {};
  const presetColor = (k) => preset?.colors?.[k] ?? 0;
  const colorKey = { skin: 'skin', eyeBrows: 'eyeBrows', eyes: 'eyes' };
  for (const f of TINTS) {
    const v = valueOf(f);
    const fromGame = (id, source) => {
      const c = index.colors.get(id >>> 0);
      if (!c?.tint) return null;
      const bytes = [...c.tint];
      return { id: id >>> 0, source, bytes, linear: bytes.map((b) => b / 255), hex: toHex(c.swatch) ?? toHex(bytes) };
    };
    let got = typeof v === 'number' && v ? fromGame(v, 'look') : null;
    if (!got && v != null && v !== 0) {
      const m = modBy('color', mods.colors, v);
      if (m?.color) got = { id: m.id, source: 'mod', mod: m.mod, bytes: m.color, linear: m.color.map((b) => b / 255), hex: toHex(m.color) };
      else {
        note(f, m ? 'mod-undrawable' : typeof v === 'string' ? 'mod-missing' : 'unknown', typeof v === 'string' ? v : hex8(v));
        got = base[f] ? fromGame(base[f], 'fallback') : null;
      }
    }
    if (!got) got = fromGame(presetColor(colorKey[f]), 'preset');
    if (!got) {
      // neither the look's nor the preset's colour is in the art: untinted (white), and said
      const id = presetColor(colorKey[f]);
      note(f, 'default', id ? hex8(id) : undefined);
      got = { id: 0, source: 'none', bytes: [255, 255, 255], linear: [1, 1, 1], hex: null };
    }
    colors[f] = got;
  }
  // the game's hair colour with a gradient nearest to a mod colour (CharacterCatalog.Nearest): the creator's hair list in
  // its order (ties go to the earlier), else every colour of the hair kind
  const nearestHair = (rgb) => {
    const hairList = index.lists?.hair?.length ? index.lists.hair.map((id) => index.colors.get(id)).filter(Boolean)
      : [...index.colors.values()].filter((c) => !c.kinds || c.kinds.some((k) => /hair/i.test(k)));
    let best = null, d = Infinity;
    for (const c of hairList) {
      if (!c.gradient || !c.swatch) continue;
      const x = colorDistance(c.swatch, rgb);
      if (x < d) { d = x; best = c; }
    }
    return best;
  };
  for (const [slot, f] of Object.entries(GRADIENTS)) {
    const v = valueOf(f);
    const game = (id, source, extra = {}) => {
      const c = index.colors.get(id >>> 0);
      return c ? { id: id >>> 0, source, gradient: c.gradient, hex: toHex(c.swatch), ...extra } : null;
    };
    let got = null;
    if (v === 0 || v == null) got = { id: 0, source: 'none', gradient: null, hex: null };
    else if (typeof v === 'number' && index.colors.has(v >>> 0)) got = game(v, 'look');
    else {
      const m = modBy('color', mods.colors, v);
      if (m?.color) {
        // owner decision 3, as Kiln.Visuals draws it today (AppearanceRuntime.EntryFor, ModLooks.BaseOf): a hair or beard
        // colour's Base, else (and for a colour of another kind) the nearest game hair colour; that colour's gradient (a
        // Base without one draws none, as GradientLookup misses in the game)
        const mod = { color: toHex(m.color), tips: toHex(m.tips ?? m.color), mod: m.mod };
        const own = m.kind === 'hair' || m.kind === 'beard';
        const b = own && m.base ? index.colors.get(m.base) ?? null : nearestHair(m.color);
        if (b) got = { id: b.id, source: 'mod', gradient: b.gradient, hex: toHex(m.color), mod };
        else if (own && m.base) note(f, 'mod-base-unknown', hex8(m.base));
        else note(f, 'mod-no-base', typeof v === 'string' ? v : hex8(v));
      } else note(f, m ? 'mod-undrawable' : typeof v === 'string' ? 'mod-missing' : 'unknown', typeof v === 'string' ? v : hex8(v));
      if (!got && base[f]) got = game(base[f], 'fallback');
      if (!got) got = { id: 0, source: 'none', gradient: null, hex: null };
    }
    colors[slot] = got;
  }

  // ---- the parts in places: their variant for the raised fits, their colours ----
  const flags = (mask) => mask.reduce((bits, f) => bits + 2 ** Math.max(0, BLEND_FLAGS.indexOf(f)), 0);
  // the most fits, all of them raised; then the one with Female, then the lowest number (native body_places)
  const variantFor = (variants) => variants.filter((v) => v.mask.length && v.mask.every((f) => blend.has(f))).sort((a, b) =>
    b.mask.length - a.mask.length || Number(b.mask.includes('Female')) - Number(a.mask.includes('Female')) || flags(a.mask) - flags(b.mask))[0];
  const channels = (c) => [(c >>> 16) & 255, (c >>> 8) & 255, c & 255];
  for (const { slot, m, viaItem, colors: own } of inPlaces) {
    if (m.hiddenFor.some((f) => (f === 'Female' || JAWS.includes(f)) && blend.has(f))) { hidden.push(slot); continue; }
    // a mod's own file: the variant for the raised fits, else the plain one; a variant whose file this launcher could not
    // copy draws nothing (never the plain file, which the game would not draw there)
    let file = m.model;
    if (file?.gltf) { const v = variantFor(m.visualModels); if (v) file = v.model; }
    let model = null, shapes = [], source = 'mod';
    if (file?.gltf) {
      model = { kind: 'gltf', url: file.gltf, attach: file.attach ?? m.model.attach ?? null,
        ...(file.materials ? { materials: file.materials } : {}), ...(file.bones ? { bones: true } : {}),
        ...(file.rig ? { rig: file.rig } : {}) };
      shapes = file.morphs;
    } else {
      const item = file?.item ? gameItemNamed(file.item) : viaItem;
      if (!item) { note(slot, 'mod-undrawable', m.name ?? hex8(m.id)); continue; }
      const v = variantFor(item.visualModels ?? []);
      const key = v ? v.model : item.visualModel;
      const found = key ? index.models.get(key) : null;
      if (!found) { if (key) note(slot, 'model-missing', key); continue; }
      model = { kind: 'game', key };
      shapes = found.blendShapes;
      source = 'like';
    }
    const has = new Set(shapes ?? []);
    const tints = own?.some((c) => c != null)
      ? TINTS.map((f, i) => (own[i] != null ? channels(own[i]) : colors[f].bytes.slice(0, 3))) : null;
    parts.push({ slot, item: m.id, name: m.name, source, mod: m.mod, gradient: m.gradient, tint: tints ? 'item' : 'body',
      ...(tints ? { tints } : {}), model, morphs: BLEND_FLAGS.filter((f) => blend.has(f) && has.has(f)).slice(0, MAX_MORPHS) });
  }

  // ---- body size ----
  const ok = (x) => typeof x === 'number' && Number.isFinite(x) && x > 0;
  const h = ok(input?.shape?.height) ? input.shape.height : 1;
  const w = ok(input?.shape?.width) ? input.shape.width : h;
  const scale = drawnHeight(h);

  return {
    format: 1,
    build: index.build,
    // the prefixes `model.key` files (index.models[key].file), gradients and glTF urls are relative to
    urls: index.urls ?? null,
    body,
    gender: female ? 'female' : 'male',
    preset: preset ? { id: preset.id, n: preset.n } : null,
    mask: [...blend].sort(byFlag),
    hidden: hidden.filter((s, i) => hidden.indexOf(s) === i),
    parts,
    colors,
    shape: { height: h, width: w },
    scale: [scale, scale, scale],
    newProportions: look.newProportions !== false,
    fallbacks,
  };
}

// ---- the data the editor's viewports share: loaded once, only when a renderer draws ----

/**
 * Where the data is served (the kiln-asset protocol). The character art (FORMAT.md section 1) has its own prefix,
 * `character/`, next to the editor art's `editor/`: `index.json` and every file it names (geo/, tex/, grad/) are relative
 * to `art`. The mods' looks (kiln-manage gameart::modded_looks) sit in the editor art's `modded/` folder, and their glTF
 * urls are relative to `editor`.
 */
export const INDEX_PATH = 'index.json';
export const MOD_LOOKS_PATH = 'modded/looks.json';
/** The two prefixes from the editor art's address (platform.js ASSET_BASE: '/assets-local/editor/' or kiln-asset://…/editor/). */
export function lookBases(editorBase) {
  const editor = String(editorBase ?? '');
  return { editor, art: editor.replace(/editor\/?$/, 'character/') };
}

let data = { index: null, mods: NO_MODS, state: 'idle' };
/** How many times the data was forgotten: the next load asks past any cache (`?v=`). */
let generation = 0;
/** `url` asked past any cache once the data was forgotten (new character art, the mods changed): the kiln-asset protocol
 *  lets the webview keep a file an hour, and new art keeps the old file names. The index and the mods' looks are read
 *  through it here; the character view reads every file the index names through it too (components/CharacterPreview.tsx),
 *  so new art never meets an old file. */
export const lookDataUrl = (url) => (generation ? `${url}${String(url).includes('?') ? '&' : '?'}v=${generation}` : url);
/** The load whose answer counts: a load the data was forgotten or set during never lands over a newer one. */
let current = 0;
const subs = new Set();
const emit = () => subs.forEach((f) => f());
let loading = null;

const withUrls = (index, urls) => (index ? { ...index, urls } : null);

/** Sets the data directly (tests, and the mock): `index` raw (readIndex) or null, `mods` raw (readModLooks), `base` the
 * editor art's address the urls are made from. */
export function setLookData({ index = null, mods = null, base = '' } = {}) {
  current++;
  loading = null;
  data = { index: withUrls(readIndex(index), lookBases(base)), mods: readModLooks(mods), state: index ? 'ready' : 'none' };
  emit();
}

async function fetchJson(url) {
  try {
    const r = await fetchArtwork(url);
    return r.ok ? await r.json() : null;
  } catch {
    return null;
  }
}

/** Starts loading the index and the mods' looks (once) from the editor art's address (platform.js ASSET_BASE). */
export function loadLookData(base) {
  if (data.state !== 'idle' || loading) return loading;
  data = { ...data, state: 'loading' };
  const urls = lookBases(base);
  const me = ++current;
  loading = Promise.all([fetchJson(lookDataUrl(`${urls.art}${INDEX_PATH}`)), fetchJson(lookDataUrl(`${urls.editor}${MOD_LOOKS_PATH}`))]).then(([index, mods]) => {
    if (me !== current) return;
    // a different major format is refused (FORMAT.md section 7): the stand-in stays
    const ok = index && (index.format == null || Math.trunc(Number(index.format)) === 1);
    data = { index: ok ? withUrls(readIndex(index), urls) : null, mods: readModLooks(mods), state: ok ? 'ready' : 'none' };
    loading = null;
    emit();
  });
  return loading;
}

/** Forgets the loaded data (new Game art, or the mods changed): the next viewport that draws loads it again. */
export function resetLookData() {
  generation++;
  current++;
  loading = null;
  data = { index: null, mods: NO_MODS, state: 'idle' };
  emit();
}

export const lookData = () => data;
export const subscribeLookData = (f) => { subs.add(f); return () => subs.delete(f); };
