// Knowledge: what the character has seen, picked up and unlocked (items, recipes). Pick entries and remove them;
// removing a high-level material also closes the recipes that need it. Upstream: src/Conhecimento.jsx.
// On the Deck (env.jsx) the level filter is set on the number pad; the search takes Steam's keyboard.
import React, { useEffect, useMemo, useState, useSyncExternalStore } from 'react';
import { Button, Modal, Tabs } from '../../ui';
import { estadoTexto } from '../shared/knowledge.mjs';
import map from '../data/conhecimento.json';
import { items, nomeConhecimento, englishKnowledgeName } from '../src/gamedata.js';
import { t, useLanguage } from '../../i18n';
import { t as tv, localeAtual } from '../src/i18n.js';
import { useEditorEnv } from './env.jsx';
import { readOnly } from './session.js';
import { gameSearch, subscribeGameNames, gameNamesGeneration } from './game-names.js';

const KIND = { i: 'editor.knowledge.kinds.item', r: 'editor.knowledge.kinds.recipe', o: 'editor.knowledge.kinds.misc' };
// upstream's state words (shared/knowledge.mjs) are Portuguese keys: tv words them in the launcher's language
const state = (v, kind) => estadoTexto(v, kind).split('+').map((p) => tv(p)).join(', ');

/** Words from a debug name the game never names ("VC_Hair_03_02_mid" → "Hair 03 02 mid"; VC_ = character looks). */
const readable = (debug) => {
  const words = debug.replace(/^VC_/, '').split(/[_\s]+/)
    .flatMap((w) => w.replace(/([a-z])([A-Z])/g, '$1 $2').replace(/([A-Za-z]{2,})(\d)/g, '$1 $2').replace(/(\d)([A-Za-z]{2,})/g, '$1 $2').split(' '))
    .filter(Boolean).map((w) => w.toLowerCase());
  if (!words.length) return debug;
  return words[0].charAt(0).toUpperCase() + words[0].slice(1) + (words.length > 1 ? ' ' + words.slice(1).join(' ') : '');
};

/** The entry's name and, for an item the game gives no name (its debug name came back), the debug name beside it. */
const naming = (info, id) => {
  if (!info) { const name = nomeConhecimento(info, id); return { name: name === `#${id}` ? null : name, raw: null }; }
  const name = nomeConhecimento(info, id);
  const debug = info.i !== undefined ? items[info.i]?.debug : null;
  return debug && name === debug ? { name: readable(debug), raw: debug } : { name, raw: null };
};

export default function Knowledge({ model, setModel }) {
  const env = useEditorEnv();
  const language = useLanguage();
  const names = useSyncExternalStore(subscribeGameNames, gameNamesGeneration);
  const [q, setQ] = useState('');
  const [above, setAbove] = useState('');
  const [kinds, setKinds] = useState('ir');
  const [sel, setSel] = useState(() => new Set());
  const [ask, setAsk] = useState(false);
  const disabled = readOnly(model);
  // A selection belongs to the current filter, never to rows the player can no longer see.
  const filter = (setter, value) => { setter(value); setSel(new Set()); setAsk(false); };
  // Search matches the names in the launcher's language: a language change re-filters the rows, so it drops the
  // selection as any other filter change does (Remove must never count rows the search no longer shows).
  useEffect(() => { setSel((p) => p.size ? new Set() : p); setAsk(false); }, [language]);
  const list = useMemo(() => {
    const n = Number(above), s = gameSearch(q.trim());
    return (model.knowledge ?? [])
      .map((k) => ({ ...k, info: map[k.id], ...naming(map[k.id], k.id) }))
      .filter((k) => kinds.includes(k.info?.t ?? 'o') && (above === '' || (k.info?.l ?? 0) > n)
        && (!s || gameSearch(k.name).includes(s) || gameSearch(englishKnowledgeName(k.info, k.id)).includes(s) || gameSearch(k.raw).includes(s) || String(k.id).includes(s)))
      .sort((a, b) => (b.info?.l ?? 0) - (a.info?.l ?? 0) || (a.name ?? '').localeCompare(b.name ?? '', localeAtual()));
  }, [model.knowledge, q, above, kinds, language, names]);
  if (!model.knowledge) return <div className="ke-empty"><span className="ke-empty-word">{t('editor.knowledge.noBlock')}</span></div>;
  const toggle = (id) => setSel((p) => { const n = new Set(p); if (n.has(id)) n.delete(id); else n.add(id); return n; });
  // All edits still go through the session's one setModel path, ready for session-wide undo/redo.
  const remove = () => {
    if (disabled) return;
    setModel({ ...model, knowledge: model.knowledge.filter((k) => !sel.has(k.id)) });
    setSel(new Set()); setAsk(false);
  };
  const unnamed = model.knowledge.filter((k) => !map[k.id]).length;
  const shown = list;
  const allOn = shown.length > 0 && shown.every((k) => sel.has(k.id));
  const someOn = !allOn && shown.some((k) => sel.has(k.id));

  return (
    <div className="ke-know">
      <div className="ke-know-bar">
        <label className="field" style={{ flex: '1 1 240px' }}><span>{t('editor.knowledge.search')}</span>
          <input data-deck-id="know-search" placeholder={t('editor.knowledge.search')} value={q} onChange={(e) => filter(setQ, e.target.value)} />
        </label>
        {env.deck ? (
          <button type="button" className="k-well compact ke-know-above" data-deck-id="know-above" data-deck-a={t('editor.common.change')}
            onClick={() => env.askNumber({ title: t('editor.knowledge.above'), value: Number(above) || 0, min: 0, max: 99, presets: [{ label: t('editor.knowledge.allLevels'), value: 0 }], onDone: (n) => filter(setAbove, n ? String(n) : '') })}>
            <span className="k-label">{t('editor.knowledge.above')}</span><span className="k-mono">{above === '' ? t('editor.knowledge.allLevels') : above}</span>
          </button>
        ) : (
          <label className="field" style={{ width: 110 }}><span>{t('editor.knowledge.above')}</span>
            <input type="number" value={above} placeholder={t('editor.knowledge.allLevels')} onChange={(e) => filter(setAbove, e.target.value)} /></label>
        )}
        <Tabs value={kinds} onChange={value => filter(setKinds, value)} aria-label={t('editor.knowledge.show')}
          items={[['ir', 'editor.knowledge.filter.itemsRecipes'], ['i', 'editor.knowledge.filter.items'], ['r', 'editor.knowledge.filter.recipes'], ['iro', 'editor.knowledge.filter.everything']].map(([id, label]) => ({ id, label: t(label) }))} />
        <span className="k-spacer" />
        <Button size="s" variant="danger" disabled={disabled || !sel.size} onClick={() => sel.size > 1 ? setAsk(true) : remove()} data-deck-id="know-remove">{sel.size ? t('editor.knowledge.removeN', { n: sel.size }) : t('editor.common.remove')}</Button>
      </div>
      <div className="ke-know-table" role="table" aria-label={t('editor.tabs.knowledge')}>
        <div className="ke-know-row head" role="row">
          <span role="columnheader"><input type="checkbox" className="k-check" disabled={disabled} checked={allOn} aria-label={t('editor.common.all')}
            ref={(el) => { if (el) el.indeterminate = someOn; }}
            onChange={() => setSel((p) => { const n = new Set(p); for (const k of shown) { if (allOn) n.delete(k.id); else n.add(k.id); } return n; })} /></span>
          <span role="columnheader">{t('editor.knowledge.kind')}</span><span role="columnheader">{t('editor.knowledge.name')}</span>
          <span role="columnheader" style={{ textAlign: 'right' }}>{t('editor.common.level')}</span><span role="columnheader">{t('editor.knowledge.state')}</span>
        </div>
        <div className="ke-know-body">
          {shown.map((k) => (
            <label key={k.id} className={'ke-know-row' + (sel.has(k.id) ? ' on' : '')} role="row">
              <span role="cell"><input type="checkbox" className="k-check" disabled={disabled} checked={sel.has(k.id)} onChange={() => toggle(k.id)} data-deck-id={`know-${k.id}`} aria-label={k.name ?? t('editor.knowledge.id', { id: k.id })} /></span>
              <span role="cell" className={`k-sc ke-kind ${k.info?.t ?? 'o'}`}>{t(KIND[k.info?.t ?? 'o'])}</span>
              <span role="cell" className="ke-know-name">
                {k.name ? <span className="k-ellipsis">{k.name}</span> : <span className="k-mono k-muted">{t('editor.knowledge.id', { id: k.id })}</span>}
                {k.raw && <span className="k-mono k-ellipsis" title={k.raw}>{k.raw}</span>}
              </span>
              <span role="cell" className="k-mono" style={{ textAlign: 'right' }}>{k.info?.l || ''}</span>
              <span role="cell" className="k-muted k-ellipsis">{state(k.value, k.info?.t)}</span>
            </label>
          ))}
          {!list.length && <div className="ke-note" style={{ padding: 12 }}>{t('editor.common.noMatch')}</div>}
        </div>
      </div>
      {ask && (env.deck ? (
        <env.Dialog name="editor-knowledge-remove" title={t('editor.knowledge.removeTitle', { n: sel.size })} onClose={() => setAsk(false)}>
          <p className="deck-note">{t('editor.knowledge.removeBody')}</p>
          <div className="k-row" style={{ justifyContent: 'flex-end', gap: 8 }}>
            <Button data-deck-id="know-cancel" onClick={() => setAsk(false)}>{t('editor.page.cancel')}</Button>
            <Button variant="danger" disabled={disabled || !sel.size} data-deck-id="know-confirm" onClick={remove}>{t('editor.knowledge.removeN', { n: sel.size })}</Button>
          </div>
        </env.Dialog>
      ) : (
        <Modal open title={t('editor.knowledge.removeTitle', { n: sel.size })} onClose={() => setAsk(false)}
          footer={<><Button data-autofocus onClick={() => setAsk(false)}>{t('editor.page.cancel')}</Button><Button variant="danger" disabled={disabled || !sel.size} onClick={remove}>{t('editor.knowledge.removeN', { n: sel.size })}</Button></>}>
          <p>{t('editor.knowledge.removeBody')}</p>
        </Modal>
      ))}
      <p className="ke-note">
        {t('editor.knowledge.count', { n: list.length, total: model.knowledge.length, count: model.knowledge.length })}
        {unnamed ? ` · ${t('editor.knowledge.unnamed', { count: unnamed })}` : ''}
        {' · '}{t('editor.knowledge.hint')}
      </p>
    </div>
  );
}
