// SPDX-License-Identifier: MIT
// The character creator's own art, made by the launcher from the player's game (kiln_manage::gameart::looks; never
// committed or bundled): `<editor art>/looks/{preset,hair,beard}/<id>.webp` (the creator's tile pictures) and
// `looks/voice/<id>.wav` (the clip the creator plays for a voice), named by the game's id in 8 hex digits.
import { ASSET_BASE } from '../src/platform.js';
import { hexId } from './looks.js';

/** The URL of a creator picture (`kind`: preset, hair, beard) or voice sample (voice), by the game's id. */
export const lookArt = (kind, value) => `${ASSET_BASE}looks/${kind}/${hexId(value)}.${kind === 'voice' ? 'wav' : 'webp'}`;
