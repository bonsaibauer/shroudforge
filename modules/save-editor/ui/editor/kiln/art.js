// The original Kiln artwork extraction is automatic and reads the selected local game.
import { useEffect, useRef } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { useAssetsStatus, startArt, artworkKey } from '../../components/GameArt';
import { useGameSel } from '../../api/hooks';
import { toast } from '../../ui';
import { t } from '../../i18n';
import { fetchArtwork, refreshArtwork } from '../native-art.jsx';
import { setGameNames } from './game-names.js';
import { resetLookData } from './look-parts.js';
export function useEditorArt() {
  const { data: status } = useAssetsStatus();
  const gameId = useGameSel(state => state.gameId);
  const query = useQueryClient();
  const attempted = useRef(new Set());
  const reported = useRef(new Set());
  useEffect(() => {
    const art = status?.editor;
    if (!art?.canExtract || art.present || art.preparing || art.error || attempted.current.has(gameId)) return;
    attempted.current.add(gameId);
    startArt('editor').catch(error => toast.error(error)).finally(() => query.invalidateQueries({ queryKey: artworkKey(gameId) }));
  }, [status, gameId, query]);
  useEffect(() => {
    for (const kind of ['editor', 'character']) {
      const error = status?.[kind].error;
      const key = `${gameId}:${kind}:${error}`;
      if (error && !reported.current.has(key)) { reported.current.add(key); toast.error(error); }
    }
  }, [status, gameId]);
  const signature = `${gameId}:${status?.editor.extracted ?? ''}:${status?.character.extracted ?? ''}`;
  useEffect(() => {
    refreshArtwork(); resetLookData();
    let live = true;
    if (status?.editor.present) fetchArtwork('./save-editor-assets/editor/names/names.json').then(response => response.ok ? response.json() : null)
      .then(names => { if (live) setGameNames(names); }).catch(() => {});
    else setGameNames(null);
    return () => { live = false; };
  }, [signature]);
  const art = status?.editor;
  return { hint: art?.preparing ? `${t('editor.art.preparing')} ${Math.round((art.progress ?? 0) * 100)} %`
    : art && !art.present && !art.error ? t(art.canExtract ? 'editor.art.localOnly' : 'editor.art.needsClient') : null };
}
