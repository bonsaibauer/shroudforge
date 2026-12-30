const SEMVER = /^[vV]?(0|[1-9]\d*)(?:\.(0|[1-9]\d*))?(?:\.(0|[1-9]\d*))?(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?(?:\+[0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*)?$/;
/** Two numbers written in digits, by value whatever their length. */
const byValue = (a: string, b: string) => (a.length !== b.length ? a.length - b.length : a < b ? -1 : a > b ? 1 : 0);
const sign = (n: number) => (n < 0 ? -1 : n > 0 ? 1 : 0);

/** A version text as kiln_manage::semver reads it: the pattern, and no numeric pre-release part with a leading zero
 *  (`1.0.0-beta.01` is not a semantic version there either). Numbers of any length still compare by value. */
const semver = (v: string) => {
  const m = SEMVER.exec(v.trim());
  return m && !m[4]?.split(".").some((p) => /^0\d+$/.test(p)) ? m : null;
};

/** Semantic version precedence of two version texts, as kiln_manage::semver reads them (`1`, `1.2`, `1.2.3-pre+build`,
 *  a leading "v"; build metadata does not order): -1, 0 or 1. null when either is not a semantic version (Nexus Mods'
 *  free text): then nothing is said from the text. */
export function compareVersions(a: string, b: string): -1 | 0 | 1 | null {
  const x = semver(a), y = semver(b);
  if (!x || !y) return null;
  for (const i of [1, 2, 3]) {
    const c = byValue(x[i] ?? "0", y[i] ?? "0");
    if (c) return sign(c) as -1 | 1;
  }
  const [p, q] = [x[4]?.split(".") ?? [], y[4]?.split(".") ?? []];
  // a release is above its pre-releases
  if (!p.length || !q.length) return sign(q.length - p.length) as -1 | 0 | 1;
  for (let i = 0; i < Math.min(p.length, q.length); i++) {
    const [m, n] = [/^\d+$/.test(p[i]), /^\d+$/.test(q[i])];
    const c = m && n ? byValue(p[i].replace(/^0+(?=\d)/, ""), q[i].replace(/^0+(?=\d)/, "")) : m ? -1 : n ? 1 : p[i] < q[i] ? -1 : p[i] > q[i] ? 1 : 0;
    if (c) return sign(c) as -1 | 1;
  }
  return sign(p.length - q.length) as -1 | 0 | 1;
}
