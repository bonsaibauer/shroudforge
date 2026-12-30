// Vanilla-safety save guard helpers: Kiln version comparison (< 0.2.0-dev.33.10),
// world summary formatting, and matching local saves to voxel-envelope scan results.
import type { LogicalSaveSlot, WorldVoxelEnvelope } from "../api/commands";
import { compareVersions } from "../api/updates";
import type { TFunction } from "../i18n";

/** First Kiln version with dynamic Solid VoxelStore expansion. */
export const MIN_SAFE_KILN_VERSION = "0.2.0-dev.33.10";

// Compare the dev tag first. A beta of 33.10 precedes 33.10 but follows 33.9.
// Keep the launcher feed's +beta.N rule separate from ordinary build metadata.
function parseKilnVersion(raw: string) {
  const text = raw.trim();
  const [version, build = ""] = text.split("+");
  const core = version.split("-")[0].replace(/^[vV]/, "").split(".");
  if (core.length !== 3 || core.some((v) => Number(v) > 0x7fffffff) || compareVersions(text, text) === null) return null;
  const secondDash = version.indexOf("-", version.indexOf("-") + 1);
  if (secondDash !== -1) {
    const base = version.slice(0, secondDash);
    const sub = "0.0.0-" + version.slice(secondDash + 1).replace(/-/g, ".");
    if (compareVersions(base, base) === null || compareVersions(sub, sub) === null) return null;
    return { base, sub };
  }
  return { base: version, sub: /^beta\.[1-9]\d{0,8}$/.test(build) ? "0.0.0-" + build : "0.0.0" };
}

export function compareKilnVersions(a: string, b: string): number | null {
  const x = parseKilnVersion(a), y = parseKilnVersion(b);
  if (!x || !y) return null;
  const base = compareVersions(x.base, y.base);
  return base === 0 ? compareVersions(x.sub, y.sub) : base;
}

/** True when `version` is a recognized Kiln version strictly older than 0.2.0-dev.33.10. */
export function isBelowDynamicVoxelStore(version: string): boolean {
  const cmp = compareKilnVersions(version, MIN_SAFE_KILN_VERSION);
  return cmp !== null && cmp < 0;
}

/** Formats an overgrown world entry for dialogs, e.g. "My World (35 altars, ~34,000 chunks)". */
export function formatOvergrownWorld(w: WorldVoxelEnvelope, t: TFunction): string {
  const name = w.displayName?.trim() || w.file;
  const chunks = Math.round(w.uniqueL6Chunks / 100) * 100 || w.uniqueL6Chunks;
  return t("voxelGuard.worldItem", { name, count: w.baseCount, altars: w.baseCount, chunks });
}

function normPath(p: string): string {
  return p.replace(/\\/g, "/").replace(/\/+/g, "/").toLowerCase();
}

/** Finds a matching overgrown world entry for a logical world slot on the Saves page. */
export function matchWorldEnvelope(
  slot: LogicalSaveSlot,
  worlds: readonly WorldVoxelEnvelope[] | undefined,
): WorldVoxelEnvelope | undefined {
  if (slot.kind !== "world" || !worlds?.length) return undefined;
  const primary = normPath(slot.primaryPath);
  const exact = worlds.find((w) => normPath(w.path) === primary);
  if (exact) return exact;
  if (slot.steamId != null) {
    const fileLow = slot.primaryFile.toLowerCase();
    return worlds.find((w) => w.steamId === slot.steamId && w.file.toLowerCase() === fileLow);
  }
  return undefined;
}
