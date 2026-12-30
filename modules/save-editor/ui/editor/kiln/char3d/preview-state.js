// SPDX-License-Identifier: MIT
// When the look editor's 3D character can draw, and what its stand-in says when it can't (the "no-art states"): plain
// data in, plain data out, so the rules are unit-tested (unit/char3d-preview.test.ts) and the launcher's wiring
// (components/CharacterPreview.tsx) only gathers the inputs. No three.js here.
//
// previewState(input) -> {state, draw, line, action, progress}
//   input  {platform: 'linux' | 'windows' | 'macos' | null, gameActive, noWebgl, software (the launcher draws without the
//           GPU this start), art: AssetsStatus.character | undefined, task: {progress} | null (the running "Prepare
//           character art"), failed: boolean (the last start of it failed and nothing newer is there), statusFailed:
//           boolean (app_assets_status could not be read: `art` is missing for that reason, not because it is loading)}
//   state  'game' | 'no-webgl' | 'software' | 'extracting' | 'updating' (outdated art made again for the new game) |
//          'remaking' (art made again for another reason: Make it now over unreadable art) | 'mac' | 'no-client' | 'failed' | 'missing' |
//          'outdated' | 'ready' | 'no-status' | 'unknown' (the status still loading: the stand-in, nothing said yet)
//   draw   whether the 3D view may mount (false: the stand-in figure, the line under it)
//   line   the i18n key of the one short sentence (null: nothing to say)
//   action null | 'prepare' (make the art now) | 'update' (make it again for the new game) | 'retry' | 'cancel' (the
//          running extraction) | 'games' (Settings > Games) | 'render' (Settings > Advanced > Drawing: the launcher's GPU
//          drawing) | 'refresh' (read the status again); LookViewport.jsx labels it editor.look.preview.actions.<action>
//   progress 0..1 of the running extraction, else null
// Order: the game running wins (the view holds no WebGL context while a client game starts or runs: shell/gameActive.ts,
// KR-PQ84), then no WebGL, then the art. Art that is there but outdated still draws (as the editor's own art does while
// it is made again): only art that is missing keeps the stand-in.

export const PREVIEW_LINES = {
  game: 'editor.look.preview.game',
  'no-webgl': 'editor.look.preview.noWebgl',
  software: 'editor.look.preview.software',
  extracting: 'editor.look.preview.extracting',
  updating: 'editor.look.preview.updating',
  remaking: 'editor.look.preview.remaking',
  mac: 'editor.look.preview.mac',
  'no-client': 'editor.look.preview.noClient',
  failed: 'editor.look.preview.failed',
  missing: 'editor.look.preview.missing',
  outdated: 'editor.look.preview.outdated',
  'no-status': 'editor.look.preview.noStatus',
};

const out = (state, draw, action = null, progress = null) => ({ state, draw, line: PREVIEW_LINES[state] ?? null, action, progress });
const pct = (task) => (task && Number.isFinite(task.progress) ? Math.min(1, Math.max(0, task.progress)) : null);

export function previewState(input = {}) {
  const { platform = null, gameActive = false, noWebgl = false, software = false, art, task = null, failed = false, statusFailed = false } = input;
  if (gameActive) return out('game', false);
  // software drawing (LIBGL_ALWAYS_SOFTWARE, compositing off): WebKitGTK gives no WebGL then; the player can turn it off
  if (software && noWebgl) return out('software', false, 'render');
  if (noWebgl) return out('no-webgl', false);
  if (!art) return statusFailed ? out('no-status', false, 'refresh') : out('unknown', false);
  if (task) {
    if (!art.present) return out('extracting', false, 'cancel', pct(task));
    return out(art.current === false ? 'updating' : 'remaking', true, 'cancel', pct(task));
  }
  if (!art.present) {
    if (art.canExtract === false) return platform === 'macos' ? out('mac', false) : out('no-client', false, 'games');
    return failed ? out('failed', false, 'retry') : out('missing', false, 'prepare');
  }
  if (art.current === false && art.canExtract !== false) return out('outdated', true, failed ? 'retry' : 'update');
  return out('ready', true);
}

/** What a failure of the 3D view (ctx.fail's error; CharacterView's `code`) says under the stand-in. */
export const FAIL_LINES = {
  'no-webgl': 'editor.look.preview.noWebgl',
  'context-lost': 'editor.look.preview.contextLost',
  'no-art': 'editor.look.preview.missing',
  undrawable: 'editor.look.preview.undrawable',
  load: 'editor.look.preview.loadFailed',
};
export const failLine = (error) => FAIL_LINES[error?.code] ?? 'editor.look.preview.loadFailed';
/** Its button: 'prepare' (make the art again) when the art's files could not be read although the launcher has art
 *  (index.json gone or unreadable: mounting again reads the same), else 'again' (mount the view again). */
export const failAction = (error) => (error?.code === 'no-art' ? 'prepare' : 'again');

/** Whether a resolved look (look-parts.js `model`) or the view's reports name a mod look drawn as the game's instead. */
export function modFallback(model, reports = []) {
  if ((model?.fallbacks ?? []).some((f) => /^mod-/.test(f.why))) return true;
  return reports.some((r) => r?.mod || /^mod model /.test(r?.part ?? ''));
}
