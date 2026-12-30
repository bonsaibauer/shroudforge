// Kiln editor views with ShroudForge controls, host services and local game artwork.
import React from 'react';
import EditorApp from './kiln/EditorApp.jsx';
import { useEditorArt } from './kiln/art.js';
import { useLanguage, t } from '../i18n';
import { Button, Banner, toast } from '../ui';
import { useAssetsStatus, startArt, artworkKey } from '../components/GameArt';
import { useQueryClient } from '@tanstack/react-query';
import { useGameSel } from '../api/hooks';
import './kiln/editor.css';
import './kiln-editor.css';

export default function KilnEditor() {
  useLanguage();
  const art = useEditorArt();
  const { data: assets, error } = useAssetsStatus();
  const query = useQueryClient();
  const gameId = useGameSel(state => state.gameId);
  return (
    <div className="kiln-editor">
      {art.hint && <Banner>{art.hint}</Banner>}
      {(error || assets?.editor.error) && <Banner tone="err" actions={<Button variant="ghost" onClick={() => startArt('editor').catch(error => toast.error(error)).finally(() => query.invalidateQueries({ queryKey: artworkKey(gameId) }))}>{t('editor.look.preview.actions.retry')}</Button>}>{error?.message ?? assets?.editor.error}</Banner>}
      <EditorApp />
    </div>
  );
}
