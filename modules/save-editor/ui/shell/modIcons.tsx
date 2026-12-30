import React from 'react'
import shroudforgeIcon from '../../../../assets/shroudedit-hammer.png'
export const EMBLEMS = { kiln: shroudforgeIcon }
export const iconRef = (_kind: unknown, entry: unknown, _fallback: unknown) => entry
export function ModIcon(_props: { kind?: unknown; entry?: unknown }) { return <img className="k-mod-icon" src={shroudforgeIcon} alt="" /> }
