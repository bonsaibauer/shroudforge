// SPDX-License-Identifier: MIT
// The game's character look lists for the appearance pickers (Appearance.jsx: the save editor's Appearance tab and the
// server character profile editor): presets, colours, voices, hairstyles and beards in the creator's order, from
// data/character-looks.json (made offline from Kiln.Visuals' shipped table by scripts/gen-character-looks.ts; one table
// per game build). The rules mirror Kiln.Visuals: CharacterLook.WithPreset, CharacterCatalog's names ("Preset 07",
// "Skin 03") and Find (by name, creator number or hex id), and owner pick D1 (2026-12-18): the game's bytes only ever
// get ids the game's own lists have, so a game without a mod still draws the character.
import data from '../data/character-looks.json';
import { ID_FIELDS } from '../shared/character-look.mjs';

const id = (hex) => parseInt(hex, 16) >>> 0;
export const hexId = (n) => (n >>> 0).toString(16).padStart(8, '0');

/** The list behind each look field (colour fields: one of the creator's colour lists). */
export const FIELD_LIST = { preset: 'presets', voice: 'voices', hair: 'hairstyles', beard: 'beards', hairColor: 'hair',
  beardColor: 'hair', skin: 'skin', eyeBrows: 'eyebrows', eyes: 'eyes' };
export const COLOR_FIELDS = ['skin', 'hairColor', 'beardColor', 'eyeBrows', 'eyes'];

function catalogOf(table) {
  const presets = table.presets.map((p) => ({ n: p.n, id: id(p.id), body: p.body, voice: id(p.voice), hair: id(p.hair),
    beard: id(p.beard), hairColor: id(p.hairColor), beardColor: id(p.beardColor), skin: id(p.skin), eyeBrows: id(p.eyeBrows), eyes: id(p.eyes) }));
  const rows = (list) => list.map((r) => ({ ...r, id: id(r.id), locked: !!r.knowledge }));
  const lists = {
    presets,
    voices: rows(table.voices),
    hairstyles: rows(table.hairstyles),
    beards: rows(table.beards),
    skin: rows(table.colors.skin),
    hair: rows(table.colors.hair),
    eyes: rows(table.colors.eyes),
    eyebrows: rows(table.colors.eyebrows),
  };
  const byId = Object.fromEntries(Object.entries(lists).map(([k, list]) => [k, new Map(list.map((r) => [r.id, r]))]));
  return {
    build: table.build, svn: table.svn, lists, byId,
    /** The presets the creator offers (the others are villagers' and other NPCs'). */
    creatorPresets: presets.filter((p) => p.n > 0),
    listOf: (field) => lists[FIELD_LIST[field]] ?? [],
    entry: (field, value) => byId[FIELD_LIST[field]]?.get(value >>> 0) ?? null,
  };
}

const catalogs = new Map();
/** The table for a game build (Steam's build id of the selected install): its own, else the newest older one, else the
 *  newest. Without a build: the newest. */
export function lookCatalog(build = null) {
  const tables = [...data.tables].sort((a, b) => (b.build ?? 0) - (a.build ?? 0));
  const want = Number(build) || null;
  const table = (want && (tables.find((t) => t.build === want) ?? tables.find((t) => (t.build ?? 0) <= want))) || tables[0];
  if (!catalogs.has(table)) catalogs.set(table, catalogOf(table));
  return catalogs.get(table);
}

/** The game's own body parts of a slot (Kiln.Visuals BodyPartSlot: "Head", "Chest" ...), in the game's order:
 *  [{n, id, name}] (data/character-looks.json `parts`, from the parts table Kiln ships). */
export const gameParts = (slot) => (data.parts?.[slot] ?? []).map((p) => ({ n: p.n, id: id(p.id), name: p.name ?? null }));

let shownBuild = null;
/** The selected install's build, set by the Appearance tab: the save checks a new look against the table its pickers
 *  showed (src/tauri-api.js writeSave). */
export const setLookBuild = (build) => { shownBuild = Number(build) || null; };
export const lookBuild = () => shownBuild;

/** Whether the game's own lists have `value` for `field`: what the game's bytes may take (owner pick D1). Mirrors
 *  Kiln.Visuals' split: body 0 or 1; a preset of the game's (none draws no body); a voice, hairstyle, beard or colour of
 *  its list, or none (0: the game's "None"). */
export function gameKnows(catalog, field, value) {
  if (field === 'body') return value === 0 || value === 1;
  if (field === 'preset') return !!catalog.entry('preset', value);
  if (!ID_FIELDS.includes(field)) return true;
  return value === 0 || !!catalog.entry(field, value);
}

/** The fields changed from `before` to `after` whose new value the game cannot draw (an empty list: the look may be
 *  written). Unchanged fields are the save's own (the game wrote them), whatever the table knows. */
export function lookProblems(before, after, catalog) {
  return ['body', ...ID_FIELDS].filter((f) => (before?.[f] ?? null) !== after[f] && !gameKnows(catalog, f, after[f]));
}

/** CharacterLook.WithPreset: the preset and every field it sets (body, voice, styles, colours). */
export function withPreset(look, presetId, catalog) {
  const p = catalog.entry('preset', presetId);
  if (!p) return { ...look, preset: presetId >>> 0 };
  return { ...look, preset: p.id, body: p.body, voice: p.voice, hair: p.hair, beard: p.beard, hairColor: p.hairColor,
    beardColor: p.beardColor, skin: p.skin, eyeBrows: p.eyeBrows, eyes: p.eyes };
}

/** CharacterLook.FromPreset: a new character's look (new proportions on, as the creator makes it). */
export const lookFromPreset = (presetId, catalog) => withPreset({ body: 0, voice: 0, preset: 0, hair: 0, beard: 0, hairColor: 0,
  beardColor: 0, skin: 0, eyeBrows: 0, eyes: 0, newProportions: true }, presetId, catalog);

/** "#rrggbb" of a colour (its creator swatch), or null. */
export function swatch(catalog, field, value) {
  const e = catalog.entry(field, value);
  return e?.swatch ? `#${e.swatch}` : null;
}

const two = (n) => String(n).padStart(2, '0');

/** A field's value in the launcher's words (`t`: the launcher's i18n): "Preset 07", "Skin 03", "Voice 04", a style's
 *  name, "Female"; an id no list has: "Unknown (0x…)". Names come from the game's text where Kiln has it (the locally
 *  extracted item names, `gameItemName`), else Kiln's names. */
export function lookLabel(t, catalog, field, value, gameItemName = null) {
  if (field === 'body') return value === 0 ? t('editor.look.female') : value === 1 ? t('editor.look.male') : t('editor.look.bodyN', { n: value });
  if ((field === 'hair' || field === 'beard') && value === 0) return t('editor.look.none');
  if (COLOR_FIELDS.includes(field) && value === 0) return t('editor.look.noColour');
  const e = catalog.entry(field, value);
  if (!e || (field === 'preset' && !e.n)) return field === 'preset' && e ? t('editor.look.npcPreset', { id: hexId(value) }) : t('editor.look.unknown', { id: hexId(value) });
  switch (field) {
    case 'preset': return t('editor.look.presetN', { n: two(e.n) });
    case 'voice': return t('editor.look.voiceN', { n: two(e.n) });
    case 'hair': case 'beard': {
      if (e.id === 0) return t('editor.look.none');
      const game = gameItemName?.(e.id);
      if (game) return game;
      // Kiln's name without its part ("Hair: Pony Bun" is "Pony Bun"; "Hair Cap: Buzz" stays)
      const name = e.name?.replace(/^(Hair|Beard): /, '');
      return name ? `${two(e.n)} · ${name}` : t('editor.look.styleN', { n: two(e.n) });
    }
    default: return t('editor.look.colourN', { n: two(e.n) });
  }
}

/** A hairstyle's or beard's name without its number ("Pony Bun", "Hair Cap: Buzz"), the game's text first; None for 0. */
export function styleName(t, catalog, field, value, gameItemName = null) {
  if (value === 0) return t('editor.look.none');
  const e = catalog.entry(field, value);
  if (!e) return null;
  return gameItemName?.(e.id) || e.name?.replace(/^(Hair|Beard): /, '') || null;
}

/** The body a voice belongs to: the body of the creator's presets that use it (0 female, 1 male), or null. */
export function voiceBody(catalog, voice) {
  const bodies = new Set(catalog.creatorPresets.filter((p) => p.voice === voice).map((p) => p.body));
  return bodies.size === 1 ? [...bodies][0] : null;
}

/** The camera view the creator uses for a field (docs/re/character-editor-creator.md "Camera views"): hair, beard and
 *  their colours the head, eye and eyebrow colour the eyes, the rest the whole body. */
export function viewOf(field) {
  if (['hair', 'hairColor', 'beard', 'beardColor'].includes(field)) return 'head';
  if (['eyes', 'eyeBrows'].includes(field)) return 'eyes';
  return 'body';
}

/** A look layer value in the launcher's words: a mod's look (no game list has it) says so, with its id. */
export function layerLabel(t, catalog, field, value) {
  if (field === 'body' || gameKnows(catalog, field, value)) return lookLabel(t, catalog, field, value);
  return t('editor.look.modValue', { id: hexId(value) });
}

// ---- server character profiles: `"appearance": {"set": {...}}` by CharacterCatalog name (docs/kiln/services/appearance.md
// "Server characters"; Kiln.Visuals ProfileLooks reads them with Find; Kiln.Saves refuses a name that is a number or
// starts with 0x) ----

/** The profile's field names, and the colour list each colour name is looked up in. */
export const PROFILE_FIELDS = ['body', 'preset', 'voice', 'hair', 'beard', 'hairColor', 'beardColor', 'skin', 'eyeBrows', 'eyes'];
const COLOUR_WORD = { skin: 'Skin', hair: 'Hair Colour', eyes: 'Eye Colour', eyebrows: 'Eyebrow Colour' };

/** Kiln.Saves' CheckName: a profile name may not be a number or start with 0x. */
const checkName = (name) => !!name && name === name.trim() && !/^0x/i.test(name) && !/^[+-]?[0-9]+$/.test(name);

/** The name a profile gives `value` (CharacterCatalog's display names): "female", "Preset 07", "Voice 04", "Skin 03",
 *  "Hair Colour 05", "Hair: Pony Bun", "none". A style whose name an earlier style of its list has too (four "Pony
 *  Bun"s: FindStyle takes the first by name) is named by its item id in hex, "910b2b2d", which FindStyle also reads and
 *  CheckName lets through when it is not all digits. null: no name a server reads as this value (a villager's preset,
 *  or a repeated style whose id is all digits). */
export function profileName(catalog, field, value) {
  if (field === 'body') return value === 0 ? 'female' : value === 1 ? 'male' : null;
  if ((field === 'hair' || field === 'beard') && value === 0) return 'none';
  const e = catalog.entry(field, value);
  if (!e || !(e.n > 0)) return null;
  switch (field) {
    case 'preset': return `Preset ${two(e.n)}`;
    case 'voice': return `Voice ${two(e.n)}`;
    case 'hair': case 'beard': {
      const first = e.name && catalog.listOf(field).find((x) => x.name?.toLowerCase() === e.name.toLowerCase());
      if (first === e) return e.name;
      const hex = hexId(e.id);
      return checkName(hex) ? hex : null;
    }
    default: return `${COLOUR_WORD[FIELD_LIST[field]]} ${two(e.n)}`;
  }
}

/** What a server makes of a profile's name (Kiln.Saves CheckName, then CharacterCatalog.Find*): the value, or null (the
 *  server refuses the profile, or this launcher's table lacks the name). */
export function resolveProfileName(catalog, field, name) {
  if (typeof name !== 'string' || !checkName(name)) return null;
  const key = name;
  if (field === 'body') return /^female$/i.test(key) ? 0 : /^male$/i.test(key) ? 1 : null;
  if ((field === 'hair' || field === 'beard') && /^none$/i.test(key)) return 0;
  const list = catalog.listOf(field);
  const lower = key.toLowerCase();
  const display = (e) => (field === 'hair' || field === 'beard' ? e.name || '' : e.n > 0 ? profileName(catalog, field, e.id) ?? '' : '');
  let hit = list.find((e) => display(e).toLowerCase() === lower);
  const hex = key.length === 8 && /^[0-9a-f]{8}$/i.test(key) ? key : null; // Find's bare hex id (CheckName lets it by)
  if (!hit && hex) hit = list.find((e) => e.id === id(hex));
  if (!hit && (field === 'hair' || field === 'beard')) hit = list.find((e) => e.name?.includes(': ') && e.name.split(': ')[1].toLowerCase() === lower);
  return hit ? hit.id : null;
}
