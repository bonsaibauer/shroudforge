// Kiln's character renderer and preparation states, supplied by the existing host.
import { useEffect, useMemo, useRef } from 'react';
import { useQueryClient } from '@tanstack/react-query';
import { registerCharacterView, artSource } from '../editor/kiln/char3d/index.js';
import { previewState } from '../editor/kiln/char3d/preview-state.js';
import { lookData } from '../editor/kiln/look-parts.js';
import { useGameSel, useGameStatus } from '../api/hooks';
import { artworkKey, useAssetsStatus, startArt, cancelArt, useExtractTask } from './GameArt';
import { toast } from '../ui';

export function useCharacterPreview() {
  const gameId = useGameSel(state => state.gameId);
  const { data: assets, isError } = useAssetsStatus();
  const { data: game } = useGameStatus();
  const task = useExtractTask(assets, 'character');
  const query = useQueryClient();
  const attempted = useRef(new Set());
  const store = useMemo(() => {
    const listeners = new Set();
    let value = previewState();
    return { get: () => value, subscribe: listener => { listeners.add(listener); return () => listeners.delete(listener); },
      set: next => { value = next; listeners.forEach(listener => listener()); }, act: () => {} };
  }, []);
  useEffect(() => registerCharacterView({ art: artSource({ index: () => lookData().index?.raw }), status: store }, { fallback: true }), [store]);
  useEffect(() => {
    store.set(previewState({ gameActive: game?.running, noWebgl: typeof WebGL2RenderingContext === 'undefined',
      art: assets?.character, task, failed: !!assets?.character.error, statusFailed: isError }));
    store.act = action => {
      if (['prepare', 'retry', 'update'].includes(action)) startArt('character').catch(error => toast.error(error))
        .finally(() => query.invalidateQueries({ queryKey: artworkKey(gameId) }));
      else if (action === 'cancel') void cancelArt('character').catch(error => toast.error(error));
      else if (action === 'refresh') void query.invalidateQueries({ queryKey: artworkKey(gameId) });
    };
  }, [assets, task?.progress, game?.running, isError, store, query, gameId]);
  useEffect(() => {
    const art = assets?.character;
    if (!assets?.editor.present || !art?.canExtract || art.present || art.preparing || art.error || game?.running || attempted.current.has(gameId)) return;
    attempted.current.add(gameId);
    startArt('character').catch(error => toast.error(error)).finally(() => query.invalidateQueries({ queryKey: artworkKey(gameId) }));
  }, [assets, game?.running, gameId, query]);
}
