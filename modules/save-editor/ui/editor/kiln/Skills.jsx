import { SvgArt } from '../native-art.jsx';
// Skills: the game's skill tree (8000×8000 units round (4000,4000), from data/skills.json) drawn in the launcher's own
// shapes: one SVG, panned by dragging and zoomed by the wheel round the pointer. Click a node for +1 level, right-click
// for −1. Nodes keep the game's skill icons (content); links and rings are lines in the glazes. Points in use, the
// total the player types (it is not in the save) and the tree checks (src/treecheck.js) sit over the tree.
// On the Deck (env.jsx) each node has a transparent button over it (SVG elements cannot be clicked by the Deck's A):
// the D-pad walks the nodes, the camera follows the focused one, A raises its level, Y lowers it, and the panel that
// hover opens on the desktop follows focus.
import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { Button } from '../../ui';
import { skills, skillName, descricaoDe, ATRIBUTOS, atributosDaArvore } from '../src/gamedata.js';
import { ui, tex } from '../src/ui.js';
import { totalKey as totalKeyOf, checkTree, gameTotal } from '../src/treecheck.js';
import { currentLocale, t } from '../../i18n';
import { t as tv } from '../src/i18n.js';
import { gameName } from './game-names.js';
import { useDeckActions, useEditorEnv } from './env.jsx';
import { readOnly } from './session.js';
import { move as moveFocus } from '../../deck/focus';

const ST = ui.skilltree;
const C = 4000;
const RING = ST.centerRingRadius;
const CLASS = { Warrior: '#ff8f45', Ranger: '#8fd6b4', Mage: '#8cbbe3', Neutral: '#f9c74f' };
const classOf = (n) => CLASS[n.class] || CLASS.Neutral;
// node radius (tree units) by type
const R = { Root: 64, Attribute: 22, PassiveSkill: 38, ActiveSkill: 50 };
const hexRgb = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)).join(',');
const pngArt = import.meta.glob('../assets/**/*.png', { eager: true, import: 'default', query: '?url' });
const artFiles = new Map(Object.entries(pngArt).map(([path, url]) => [path.toLowerCase(), url]));
const skillKey = (name) => String(name || '').normalize('NFD').replace(/[\u0300-\u036f]/g, '').toUpperCase().replace(/[^A-Z0-9]/g, '');
const artKeys = new Map(Object.entries(pngArt).map(([path, url]) => [skillKey(path.replace(/\.png$/i, '')), url]));
const artUrl = (folder, file) => artFiles.get(`../assets/${folder}/${file}`.toLowerCase()) || artKeys.get(skillKey(`../assets/${folder}/${file}`));
const skillArtFor = (n, enabled) => {
  const names = [n.en, n.icon?.replace(/_(unlocked|out_of_reach)$/i, '')].map(skillKey).filter(Boolean);
  for (const name of names) {
    const stateArt = artUrl('skills', `${name}${enabled ? '' : '_GRAY'}.png`);
    if (stateArt) return stateArt;
    const regularArt = artUrl('skills', `${name}.png`);
    if (regularArt) return regularArt;
  }
  return undefined;
};
const FRAME_COLOR = { Warrior: 'red', Ranger: 'green', Mage: 'blue', Neutral: 'gold' };
const nodeFrameFor = (n, state) => {
  if (n.type === 'Root') return artUrl('nodes', 'gold_large.png');
  const color = FRAME_COLOR[n.class] || 'blue';
  const tier = n.type === 'ActiveSkill' ? 'large' : n.maxLevel > 1 ? 'medium' : 'small';
  if (state === 'off') return artUrl('nodes', `${tier}_gray.png`);
  return artUrl('nodes', `${color}_${tier}${state === 'reach' ? '_2' : ''}.png`)
    || artUrl('nodes', `${color}_${tier}.png`)
    || artUrl('nodes', `${tier}_gray.png`);
};
const TREE_LABEL_ART = {
  'sobrevivente': ['SURVIVOR', 379], 'mestre das feras': ['BEASTMASTER', 490], 'defensor': ['RANGER', 321],
  'assassino': ['ASSASSIN', 369], 'malandragem': ['TRICKSTER', 399], 'bruxaria': ['WIZARD', 319],
  'curandeiro': ['HEALER', 306], 'bruxaria combatente': ['BATTLEMAGE', 443], 'tanque': ['TANK', 224],
  'guerreiro': ['WARRIOR', 364], 'barbárie': ['BARBARIAN', 418], 'atleta': ['ATHLETE', 313],
};
const TREE_VIEW_RADIUS = Math.max(
  ...Object.values(skills.nodes).map((n) => Math.max(Math.abs(n.x - C), Math.abs(n.y - C))),
  ...ST.classHints.map((hint) => RING + hint.distance),
);

const nodes = Object.entries(skills.nodes).map(([id, n]) => ({ id: Number(id), ...n }));
const byId = new Map(nodes.map((n) => [n.id, n]));
const adj = new Map(nodes.map((n) => [n.id, new Set()]));
for (const [a, b] of skills.links) { adj.get(a)?.add(b); adj.get(b)?.add(a); }
const BASE_ATTR = 10;

// A server profile can supply its own point budget. Null means it depends on the player at login.
export default function Skills({ model, setModel, profileBudget }) {
  const env = useEditorEnv();
  const disabled = readOnly(model);
  const [focused, setFocused] = useState(null);
  const levels = useMemo(() => new Map(model.skills.map((s) => [s.id, s.level])), [model.skills]);
  const modSkills = useMemo(() => model.skills.filter((s) => !byId.has(s.id)), [model.skills]);
  const namedMods = modSkills.map((s) => ({ ...s, name: gameName('skills', s.id, currentLocale()) })).filter((s) => s.name);
  const active = (id) => byId.get(id)?.type === 'Root' || (levels.get(id) || 0) > 0;
  const stateOf = (n) => (active(n.id) ? 'on' : [...adj.get(n.id)].some(active) ? 'reach' : 'off');
  const used = model.skills.reduce((s, x) => s + (byId.get(x.id)?.cost || 0) * x.level, 0);

  // the total is not in the character save (part of it comes from the world): the player types what the game shows
  const totalKey = totalKeyOf(model);
  const readTotal = () => { try { const v = localStorage.getItem(totalKey); return v === null ? null : Number(v); } catch { return null; } };
  const [typed, setTotal] = useState(readTotal);
  // the game's own total (level and skill-point knowledge, as the game works it out at load): not stored, not editable
  const derived = profileBudget === undefined ? gameTotal(model) : profileBudget;
  const total = profileBudget === undefined ? derived ?? typed : profileBudget;
  const [editTotal, setEditTotal] = useState(false);
  const [draft, setDraft] = useState('');
  useEffect(() => { setTotal(readTotal()); }, [totalKey]);
  const saveTotal = (typed = draft) => {
    const v = Math.max(0, Math.floor(Number(typed)) || 0);
    try { localStorage.setItem(totalKey, String(v)); } catch { /* no storage: this session only */ }
    setTotal(v); setEditTotal(false);
  };
  const askTotal = (from) => {
    if (env.deck) env.askNumber({ title: t('editor.skills.total'), value: from, min: 0, max: 999, onDone: (n) => saveTotal(String(n)) });
    else { setDraft(String(from)); setEditTotal(true); }
  };
  const { daArvore } = atributosDaArvore(model.skills);
  const { problems } = checkTree(model, profileBudget);
  // a read-only save (session.readOnly) takes no change, and a click on the tree would do nothing without a word: say why
  const warnings = [...(readOnly(model) ? [t('editor.page.readOnlyError', { erro: tv(model.error || '') })] : []), ...problems];

  const setLevel = (id, lv) => {
    const n = byId.get(id);
    if (disabled || !n || n.type === 'Root') return;
    const max = n.maxLevel || 1;
    lv = Math.max(0, Math.min(max, lv));
    const list = model.skills.some((s) => s.id === id)
      ? model.skills.map((s) => (s.id === id ? { ...s, level: lv } : s))
      : [...model.skills, { id, level: lv }];
    setModel({ ...model, skills: list.filter((s) => s.level > 0 || model.skills.some((o) => o.id === s.id)) });
  };

  // the camera: the box's size, the point at its centre and the zoom (screen px per tree unit)
  const box = useRef(null);
  const [size, setSize] = useState({ w: 1000, h: 600 });
  const fit = (w, h) => Math.min(w, h) / (TREE_VIEW_RADIUS * 2.12);
  const [view, setView] = useState(null);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return undefined;
    const measure = () => {
      const w = el.clientWidth || 1000, h = el.clientHeight || 600;
      setSize({ w, h });
      setView((v) => v ?? { x: C, y: C, z: fit(w, h) * (env.deck ? 2.4 : 1) });
    };
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  // the Deck starts closer in: the camera follows the focused node
  const start = () => (env.deck ? { x: C, y: C, z: fit(size.w, size.h) * 2.4 } : { x: C, y: C, z: fit(size.w, size.h) });
  const v = view ?? start();
  const zMin = fit(size.w, size.h) * 0.45, zMax = fit(size.w, size.h) * 8;
  const zoomAt = (f, cx = size.w / 2, cy = size.h / 2) => setView((o) => {
    const p = o ?? v;
    const z = Math.max(zMin, Math.min(zMax, p.z * f));
    const wx = p.x + (cx - size.w / 2) / p.z, wy = p.y + (cy - size.h / 2) / p.z;
    return { x: wx - (cx - size.w / 2) / z, y: wy - (cy - size.h / 2) / z, z };
  });
  useEffect(() => {
    const el = box.current;
    if (!el) return undefined;
    const wheel = (e) => {
      if (e.target instanceof Element && e.target.closest('.ke-tree-mods-list')) return;
      e.preventDefault();
      const r = el.getBoundingClientRect();
      zoomAt(e.deltaY > 0 ? 0.88 : 1.14, e.clientX - r.left, e.clientY - r.top);
    };
    el.addEventListener('wheel', wheel, { passive: false });
    return () => el.removeEventListener('wheel', wheel);
  });
  const drag = useRef(null);
  const down = (e) => { if (e.button === 0 || e.button === 1) drag.current = { sx: e.clientX, sy: e.clientY, v, moved: false }; };
  const move = (e) => {
    const d = drag.current;
    if (!d) return;
    const dx = e.clientX - d.sx, dy = e.clientY - d.sy;
    if (Math.abs(dx) + Math.abs(dy) > 4) d.moved = true;
    if (d.moved) setView({ ...d.v, x: d.v.x - dx / d.v.z, y: d.v.y - dy / d.v.z });
  };
  // the click on a node comes after pointerup: keep `moved` until then
  useEffect(() => {
    const up = () => { setTimeout(() => { drag.current = null; }, 0); };
    window.addEventListener('pointerup', up);
    return () => window.removeEventListener('pointerup', up);
  }, []);
  const [hover, setHover] = useState(null);
  // the Deck: the focused node is the one Y lowers, and the camera centres on it
  const follow = (n) => { setHover(n); setView((o) => ({ ...(o ?? v), x: n.x, y: n.y })); };
  useDeckActions(env.deck ? [
    { button: 'y', label: t('editor.skills.minusLevel'), disabled: disabled || !hover || hover.type === 'Root' || !(levels.get(hover.id) > 0), run: () => { if (hover && hover.type !== 'Root') setLevel(hover.id, (levels.get(hover.id) || 0) - 1); } },
  ] : null);

  const linkKind = (a, b) => (active(a) && active(b) ? 'on' : active(a) || active(b) ? 'reach' : 'off');
  const links = useMemo(() => {
    const order = { off: 0, reach: 1, on: 2 };
    return skills.links.map(([a, b]) => [a, b, linkKind(a, b)]).sort((p, q) => order[p[2]] - order[q[2]]);
  }, [levels]);
  const vb = `${v.x - size.w / 2 / v.z} ${v.y - size.h / 2 / v.z} ${size.w / v.z} ${size.h / v.z}`;
  const showText = v.z > 0.08;

  return (
    <div className="ke-skills">
      <div className="ke-skills-summary">
      <div className="ke-tree-points" onPointerDown={(e) => e.stopPropagation()}>
        <div><span className="k-label">{t('editor.skills.used')}</span><b className="k-num">{used}</b></div>
        <div>
          <span className="k-label">{t('editor.skills.available')}</span>
          {derived !== null
            ? <span className={'ke-tree-avail k-num' + (total - used < 0 ? ' neg' : '')}>{total - used}</span>
            : profileBudget === null
            ? <span className="ke-note">{t('servers.characters.atLogin')}</span>
            : total === null
            ? <button type="button" className="k-link" onClick={() => askTotal(used)}>{t('editor.skills.enterTotal')}</button>
            : <button type="button" className={'ke-tree-avail k-num' + (total - used < 0 ? ' neg' : '')} title={t('editor.skills.changeTotal')} onClick={() => askTotal(total)}>{total - used}</button>}
        </div>
        {derived !== null && <span className="ke-note ke-tree-from-game">{t('editor.skills.totalFromGame', { total })}</span>}
        {modSkills.length > 0 && (
          <section className="ke-tree-mods" data-testid="mod-skills">
            <span className="k-label">{t('editor.skills.fromMods', { count: modSkills.length })}</span>
            <span className="ke-note">{t('editor.skills.fromModsNote')}</span>
            {namedMods.length > 0 && (
              <ul className="ke-tree-mods-list" data-deck-id="mod-skills" data-deck-focus={env.deck ? '' : undefined} tabIndex={0}>
                {namedMods.map((s) => (
                  <li key={s.id}>
                    <span>{s.name}</span>{' '}
                    <span className="k-mono k-muted">{t('editor.common.levelN', { n: s.level })}</span>
                  </li>
                ))}
              </ul>
            )}
          </section>
        )}
        {editTotal && (
          <div className="ke-tree-total">
            <span className="ke-note">{t('editor.skills.totalHint')}</span>
            <span className="k-row" style={{ gap: 6, flexWrap: 'nowrap' }}>
              <span className="field"><input style={{ width: 90 }} autoFocus type="number" value={draft} onChange={(e) => setDraft(e.target.value)}
                onKeyDown={(e) => { if (e.key === 'Enter') saveTotal(); if (e.key === 'Escape') setEditTotal(false); }} aria-label={t('editor.skills.total')} /></span>
              <Button size="s" onClick={() => saveTotal()}>{t('common.ok')}</Button>
            </span>
          </div>
        )}
      </div>

      <dl className="ke-attrs ke-tree-attrs" onPointerDown={(e) => e.stopPropagation()}>
        {ATRIBUTOS.map((a) => <div key={a}><dt className="k-label">{tv(a)}</dt><dd className="k-num">{BASE_ATTR + daArvore[a]}</dd></div>)}
      </dl>

      </div>
      {warnings.length > 0 && <div className="ke-tree-warn" role="alert">{warnings.join(' · ')}</div>}

    <div className={'ke-tree' + (env.deck ? ' deck' : '')} ref={box} onPointerDown={down} onPointerMove={move}>
      <svg className="ke-tree-svg" viewBox={vb} preserveAspectRatio="xMidYMid meet" aria-label={t('editor.skills.tree')} role={env.deck ? 'img' : 'group'}>
        <defs>
          <radialGradient id="ke-hearth"><stop offset="0" stopColor="rgba(190,145,255,.16)" /><stop offset="1" stopColor="rgba(190,145,255,0)" /></radialGradient>
        </defs>
        <circle cx={C} cy={C} r={RING * 2.6} fill="url(#ke-hearth)" />
        <circle cx={C} cy={C} r={RING} fill="none" stroke="rgba(196,163,255,.22)" strokeWidth={4} />
        <circle cx={C} cy={C} r={RING - 26} fill="none" stroke="rgba(196,163,255,.12)" strokeWidth={2} strokeDasharray="10 16" />
        {links.map(([a, b, k], i) => {
          const A = byId.get(a), B = byId.get(b);
          if (!A || !B) return null;
          return k === 'on'
            ? <g key={i}><line x1={A.x} y1={A.y} x2={B.x} y2={B.y} stroke="rgba(184,139,255,.23)" strokeWidth={22} strokeLinecap="round" /><line x1={A.x} y1={A.y} x2={B.x} y2={B.y} stroke="#c5a5ff" strokeWidth={7} strokeLinecap="round" /></g>
            : <line key={i} x1={A.x} y1={A.y} x2={B.x} y2={B.y} stroke={k === 'reach' ? 'rgba(184,171,234,.42)' : 'rgba(155,146,198,.2)'} strokeWidth={k === 'reach' ? 6 : 5} strokeLinecap="round" />;
        })}
        {ST.classHints.map((h, i) => {
          const r = RING + h.distance, a = (h.angle * Math.PI) / 180;
          const [asset, width] = TREE_LABEL_ART[h.label.toLowerCase()] || [];
          if (!asset) return null;
          const w = width * 0.9, height = 112 * 0.9;
          return <image key={i} href={artUrl('labels', `${asset}.png`)} x={C + Math.cos(a) * r - w / 2} y={C + Math.sin(a) * r - height / 2} width={w} height={height} preserveAspectRatio="none" className="ke-tree-label" aria-label={tv(h.label)} />;
        })}
        {nodes.map((n) => {
          const st = stateOf(n), lv = levels.get(n.id) || 0, col = classOf(n), r = R[n.type] ?? 30;
          const rgb = hexRgb(col);
          const isRoot = n.type === 'Root';
          const frameArt = nodeFrameFor(n, st);
          const skillArt = n.type === 'Attribute' ? undefined : skillArtFor(n, st === 'on');
          const click = () => { if (!drag.current?.moved && !isRoot) setLevel(n.id, lv + 1); };
          const ctx = (e) => { e.preventDefault(); if (!isRoot) setLevel(n.id, lv - 1); };
          return (
            <g key={n.id} className={`ke-node ${st}`} transform={`translate(${n.x} ${n.y})`} onClick={click} onContextMenu={ctx}
              role={env.deck ? undefined : 'button'} tabIndex={env.deck ? undefined : 0} aria-disabled={!env.deck && (disabled || isRoot) || undefined}
              aria-label={env.deck ? undefined : isRoot ? skillName(n.id) : t('editor.skills.nodeLabel', { name: skillName(n.id), level: lv, max: n.maxLevel || 1 })}
              style={env.deck ? undefined : { outline: 'none' }}
              onFocus={env.deck ? undefined : () => { setFocused(n.id); follow(n); }}
              onBlur={env.deck ? undefined : () => { setFocused(null); setHover((h) => h === n ? null : h); }}
              onKeyDown={env.deck ? undefined : (e) => {
                if (e.ctrlKey || e.altKey || e.metaKey) return;
                const dir = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'up', ArrowDown: 'down' }[e.key];
                if (dir) { e.preventDefault(); moveFocus(e.currentTarget.ownerSVGElement, dir); }
                else if (['Enter', ' ', '+', '=', '-', 'Backspace', 'Delete'].includes(e.key)) {
                  e.preventDefault(); setLevel(n.id, lv + (['-', 'Backspace', 'Delete'].includes(e.key) ? -1 : 1));
                }
              }}
              onPointerEnter={() => setHover(n)} onPointerLeave={() => setHover((h) => h === n ? byId.get(focused) ?? null : h)}>
              {focused === n.id && <circle data-skill-focus="" r={Math.max(r * 1.5, 40)} fill="none" stroke="var(--k-gold-400)" strokeWidth={2 / v.z} pointerEvents="none" />}
              {st === 'on' && !isRoot && <circle r={r * 1.9} fill={`rgba(${rgb},.16)`} />}
              {frameArt
                ? <image href={frameArt} x={-r} y={-r} width={2 * r} height={2 * r} preserveAspectRatio="none" />
                : isRoot
                ? <rect x={-r * 0.7} y={-r * 0.7} width={r * 1.4} height={r * 1.4} transform="rotate(45)" fill="#2a1a0e" stroke="#f9c74f" strokeWidth={6} />
                : <circle r={r} fill={st === 'on' ? `rgba(${rgb},.3)` : 'rgba(18,16,29,.92)'} stroke={st === 'off' ? 'rgba(185,174,225,.34)' : col} strokeOpacity={st === 'reach' ? 0.72 : 1} strokeWidth={st === 'on' ? 6 : 4} />}
              {n.type !== 'Attribute' && (skillArt
                ? <image href={skillArt} x={-r * 0.72} y={-r * 1.08} width={r * 1.44} height={r * 2.16} preserveAspectRatio="xMidYMid meet" opacity={st === 'off' ? 0.72 : st === 'reach' ? 0.88 : 1} />
                : n.icon && <SvgArt href={tex(st === 'on' ? n.icon : n.iconOff || n.icon)} x={-r * 0.72} y={-r * 0.72} width={r * 1.44} height={r * 1.44} opacity={st === 'off' ? 0.4 : st === 'reach' ? 0.75 : 1} />)}
              {n.type === 'Attribute' && <circle r={r * 0.32} fill={st === 'on' ? col : st === 'reach' ? `rgba(${rgb},.5)` : 'rgba(255,190,140,.18)'} />}
              {showText && n.maxLevel > 1 && <text y={r + 30} className={'ke-node-lv' + (lv ? ' on' : '')} textAnchor="middle">{lv}/{n.maxLevel}</text>}
              <circle r={Math.max(r * 1.25, 30)} fill="transparent" />
            </g>
          );
        })}
      </svg>

      <div className="ke-tree-zoom" onPointerDown={(e) => e.stopPropagation()}>
        <Button variant="ghost" onClick={() => zoomAt(1.25)} aria-label={t('editor.skills.zoomIn')}>+</Button>
        <Button variant="ghost" onClick={() => zoomAt(0.8)} aria-label={t('editor.skills.zoomOut')}>−</Button>
        <Button variant="ghost" onClick={() => setView(start())}>{t('editor.skills.centre')}</Button>
      </div>

      {env.deck && (
        <div className="ke-tree-keys">
          {nodes.map((n) => {
            const r = Math.max(14, (R[n.type] ?? 30) * v.z * 1.2);
            const lv = levels.get(n.id) || 0;
            return (
              <button key={n.id} type="button" className="ke-tree-key" data-deck-id={`node-${n.id}`}
                data-deck-a={disabled || n.type === 'Root' ? '-' : lv >= (n.maxLevel || 1) ? '-' : t('editor.skills.plusLevel')}
                aria-label={`${skillName(n.id)}${n.type !== 'Root' ? `: ${lv}/${n.maxLevel || 1}` : ''}`} aria-disabled={disabled || n.type === 'Root' || undefined}
                style={{ left: (n.x - v.x) * v.z + size.w / 2 - r, top: (n.y - v.y) * v.z + size.h / 2 - r, width: 2 * r, height: 2 * r }}
                onFocus={() => follow(n)} onClick={() => { if (n.type !== 'Root') setLevel(n.id, lv + 1); }} />
            );
          })}
        </div>
      )}

      {hover && (
        <div className="ke-tree-tip">
          <span className="k-sc" style={{ color: classOf(hover) }}>{t(`editor.skills.class.${CLASS[hover.class] ? hover.class.toLowerCase() : 'neutral'}`)}{hover.type !== 'Root' ? ` · ${t('editor.skills.cost', { n: hover.cost })}` : ''}{hover.maxLevel ? ` · ${t('editor.skills.maxN', { n: hover.maxLevel })}` : ''}</span>
          <strong className="ke-tree-tip-name">{skillName(hover.id)}</strong>
          {descricaoDe(hover) && <span className="ke-tree-tip-desc">{descricaoDe(hover).replace(/%k/g, '?')}</span>}
          {hover.type !== 'Root' && <span className="ke-note">{env.deck ? t('editor.skills.deckHint') : t('editor.skills.keyboardHint')}</span>}
        </div>
      )}
    </div>
    </div>
  );
}
