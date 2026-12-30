import { ArtImage } from '../native-art.jsx';
// The inspector beside the slots (Inventory, Equipment): one item's name, rarity, count, level, upgrades, gem,
// durability and water, its attribute lines (src/itemstats.js), Duplicate and Remove. The rules are upstream's
// (src/ItemEditor.jsx): the level includes the upgrades; the rarity caps the upgrades; a gem lives in the 5 socket bytes.
// The level is one the game keeps (kiln/levels.js): a one-level item (crafted gear, eternal spells) shows its level
// with the rule instead of a field, other items take levels in their range plus upgrades; a saved level the game
// resets is shown as saved, with a warning and the level the game keeps on offer.
import React from 'react';
import { Button } from '../../ui';
import { items, itemName, skills, skillName } from '../src/gamedata.js';
import { rarityOf, rarityColor } from '../src/ui.js';
import { atributosDe, melhoriasDe, temEstatisticas, armaduraDe, danoDe } from '../src/itemstats.js';
import { t } from '../../i18n';
import { localeAtual } from '../src/i18n.js';
import { Meter, RarityPick, Row, Stepper, UpgradePick, categoryWord, iconOf, rarityWord, tierOf } from './parts.jsx';
import { aboveStack, amountLimit, MAX_AMOUNT } from './amounts.js';
import { clampItemLevel, keptLevel, keptRange, MAX_ITEM_LEVEL, setItemUpgrades, upgradeLimit } from './levels.js';
import { useEditorEnv } from './env.jsx';

const NO_GEM = '0000000000';
function readSocket(hex) {
  if (!hex || hex.length !== 10 || hex === NO_GEM) return { itemId: 0, level: 0 };
  const b = hex.match(/../g).map((x) => parseInt(x, 16));
  return { itemId: ((b[3] << 24) | (b[2] << 16) | (b[1] << 8) | b[0]) >>> 0, level: b[4] };
}
function writeSocket({ itemId, level }) {
  if (!itemId) return NO_GEM;
  return [itemId & 0xff, (itemId >>> 8) & 0xff, (itemId >>> 16) & 0xff, (itemId >>> 24) & 0xff, level & 0xff]
    .map((x) => x.toString(16).padStart(2, '0')).join('');
}
// Mod overlays merge after this module loads: read the current table when socket choices are used.
const gemList = () => Object.keys(items).filter((id) => items[id].category === 'WeaponGem').map(Number)
  .sort((a, b) => itemName(a).localeCompare(itemName(b), localeAtual()));
/** The number pad's quick values for a stack: the game's stack size and what the save holds. */
const amountPresets = (maxStack) => [{ label: t('editor.common.gameStack', { n: maxStack }), value: maxStack }, { label: t('editor.common.maxAmount', { n: MAX_AMOUNT }), value: MAX_AMOUNT }];

/** The panel with nothing chosen, an empty slot, or an item. */
export function Inspector({ entry, empty, onChange, onRemove, onDuplicate, caption, warn, disabled = false }) {
  return (
    <aside className="ke-insp" aria-label={t('editor.inspector.item')}>
      {caption && <div className="k-label">{caption}</div>}
      {warn && <div className="ke-note err">{warn}</div>}
      {entry ? <ItemForm disabled={disabled} entry={entry} onChange={onChange} onRemove={onRemove} onDuplicate={onDuplicate} /> : empty}
    </aside>
  );
}

function ItemForm({ entry, onChange, onRemove, onDuplicate, disabled }) {
  const env = useEditorEnv();
  const it = items[entry.itemId];
  const r = rarityOf(entry);
  const set = (k, v) => onChange({ ...entry, [k]: v });
  // the item's level includes its upgrades (a Fitted Bow: base 11 + 5 = 16): changing upgrades moves the level too,
  // or the game drops the change
  const baseLevel = entry.level !== undefined ? entry.level - (entry.upgrades ?? 0) : undefined;
  const upgradesMax = upgradeLimit(entry);
  const setUpgrades = (u, rarity) => onChange(setItemUpgrades(entry, u, rarity));
  // the game's rule for this item (null: a mod's item or one without a level range, bounded by the byte only)
  const kept = keptRange(entry);
  const keep = keptLevel(entry);
  const fixed = kept !== null && kept.min === kept.max;
  // the upgrades count in the level only where the item has them and its type has perks (a gem, a Wooden Shield: no)
  const counted = entry.upgrades !== undefined && (kept === null || kept.perks);
  const tier = tierOf(entry.itemId);
  const stack = it?.maxStack > 1;
  const gem = entry.socket !== undefined ? readSocket(entry.socket) : null;
  const setGem = (c) => {
    const next = { ...gem, ...c };
    next.level = clampItemLevel({}, next.level);
    set('socket', writeSocket(next));
  };
  const kind = [categoryWord(it?.category), tier && t('editor.common.tierN', { n: tier }), stack && t('editor.inspector.stacksTo', { n: it.maxStack })].filter(Boolean).join(' · ');
  return (
    <>
      <header className="ke-insp-head">
        <span className="ke-insp-icon" style={{ '--r': rarityColor(r) }}><ArtImage src={iconOf(entry.itemId)} alt="" /></span>
        <div className="ke-insp-titles">
          {r >= 1 && r <= 5 && <span className="k-sc ke-insp-rar" style={{ color: rarityColor(r) }}>{rarityWord(r)}</span>}
          {/* the game's internal name (Armor_T5_..._Helmet) only on a hover: no id line under names (owner rule) */}
          <h2 className="ke-insp-name" title={it?.debug || undefined}>{itemName(entry.itemId)}</h2>
          <span className="ke-insp-kind">{kind}</span>
        </div>
      </header>

      <dl className="ke-form">
        {entry.maxUpgrades !== undefined && (
          <Row label={t('editor.common.rarity')}><RarityPick disabled={disabled} value={entry.maxUpgrades} onChange={(v) => setUpgrades(Math.min(entry.upgrades ?? 0, v), v)} /></Row>
        )}
        {/* an amount above the game's stack size is kept where a mod raised stack sizes, which the editor cannot
            know: it says so instead of refusing (amounts.js). Max is the game's own stack. */}
        {(stack || entry.count !== 1) && (
          <Row label={t('editor.common.amount')} note={aboveStack(it?.maxStack, entry.count) && (
            <span className="ke-note warn">{t('editor.common.aboveStack', { n: it.maxStack })}</span>
          )}>
            <span className="k-row" style={{ gap: 10 }}>
              <Stepper disabled={disabled} value={entry.count} min={1} max={amountLimit(it?.maxStack, entry.count)} big={10} label={t('editor.common.amount')} onChange={(v) => set('count', v)}
                presets={stack ? amountPresets(it.maxStack) : undefined} />
              {stack && <button type="button" className="k-link" disabled={disabled} onClick={() => set('count', it.maxStack)}>{t('editor.inspector.max')}</button>}
            </span>
          </Row>
        )}
        {/* Limits apply to edits, not the saved value shown here. The total level includes applied upgrades. */}
        {entry.level !== undefined && (
          <Row label={t('editor.common.level')} note={(
            <>
              {counted && <span className="ke-note">{t('editor.inspector.levelSplit', { base: baseLevel, count: entry.upgrades })}</span>}
              {/* the rule: one level or a range, plus the upgrades where they count (a gem in the bag has none) */}
              {kept && <span className="ke-note">{fixed
                ? (!counted ? t('editor.inspector.levelFixedPlain', { min: kept.min }) : t('editor.inspector.levelFixed', { min: kept.min }))
                : (!counted ? t('editor.inspector.levelKeptPlain', { lo: kept.lo, hi: kept.hi })
                  : t('editor.inspector.levelKept', { lo: kept.lo, hi: kept.hi, min: kept.min, max: kept.max }))}</span>}
              {kept && keep !== entry.level && (
                <span className="ke-note warn">
                  {t('editor.inspector.levelReset', { level: entry.level, kept: keep })}{' '}
                  <button type="button" className="k-link" disabled={disabled} data-deck-id="item-level-kept" onClick={() => set('level', keep)}>{t('editor.inspector.levelUseKept', { n: keep })}</button>
                </span>
              )}
              {!kept && it?.modded && <span className="ke-note">{t('editor.inspector.levelModItem')}</span>}
            </>
          )}>
            {fixed ? <span className="k-num ke-level-fixed">{entry.level}</span> : (
              <Stepper disabled={disabled} value={entry.level} min={kept ? kept.lo : Math.min(entry.upgrades ?? 0, upgradesMax)} max={kept ? kept.hi : MAX_ITEM_LEVEL}
                label={t('editor.common.level')} onChange={(v) => set('level', clampItemLevel(entry, v))} />
            )}
          </Row>
        )}
        {entry.upgrades !== undefined && entry.maxUpgrades !== undefined && (
          <Row label={t('editor.common.upgrades')} note={<span className="ke-note">{t('editor.inspector.upgradesHint')}</span>}>
            <UpgradePick disabled={disabled} value={entry.upgrades} max={upgradesMax} onChange={(v) => setUpgrades(v)} />
          </Row>
        )}
        {gem && (
          <Row label={t('editor.inspector.gem')} note={gem.itemId > 0 && !items[gem.itemId] && <span className="ke-note warn">{t('editor.inspector.gemUnknown', { id: gem.itemId })}</span>}>
            {env.deck ? (
              <button type="button" disabled={disabled} className="k-select ke-select ke-pick" data-deck-id="item-gem" data-deck-a={t('editor.common.change')} aria-label={`${t('editor.inspector.gem')}: ${gem.itemId ? itemName(gem.itemId) : t('editor.inspector.noGem')}`}
                onClick={() => env.choose({ title: t('editor.inspector.gem'), value: gem.itemId, options: [{ value: 0, label: t('editor.inspector.noGem') }, ...gemList().map((id) => ({ value: id, label: itemName(id) }))],
                  onDone: (id) => setGem({ itemId: id, level: id && !gem.itemId ? Math.max(1, items[id]?.minLevel || 1) : gem.level }) })}>
                {gem.itemId ? itemName(gem.itemId) : t('editor.inspector.noGem')}
              </button>
            ) : (
              <span className="field"><select disabled={disabled} value={gem.itemId} aria-label={t('editor.inspector.gem')}
                onChange={(e) => { const id = Number(e.target.value); setGem({ itemId: id, level: id && !gem.itemId ? Math.max(1, items[id]?.minLevel || 1) : gem.level }); }}>
                <option value={0}>{t('editor.inspector.noGem')}</option>
                {gemList().map((id) => <option key={id} value={id}>{itemName(id)}</option>)}
              </select></span>
            )}
          </Row>
        )}
        {gem && gem.itemId > 0 && (
          <Row label={t('editor.inspector.gemLevel')}>
            <Stepper disabled={disabled} value={gem.level} min={1} max={MAX_ITEM_LEVEL} label={t('editor.inspector.gemLevel')} onChange={(v) => setGem({ level: v })} />
          </Row>
        )}
        {entry.durability !== undefined && (
          <Row label={t('editor.inspector.durability')}>
            <span className="k-row" style={{ gap: 12, flexWrap: 'nowrap' }}>
              <Meter disabled={disabled} label={t('editor.inspector.durability')} value={entry.durability} max={entry.maxDurability} tone={entry.durability / entry.maxDurability < 0.25 ? 'low' : ''} onChange={(v) => set('durability', v)} />
              <button type="button" className="k-link" disabled={disabled || entry.durability >= entry.maxDurability} onClick={() => set('durability', entry.maxDurability)}>{t('editor.inspector.repair')}</button>
            </span>
          </Row>
        )}
        {entry.liquid !== undefined && (
          <Row label={t('editor.inspector.water')}>
            <span className="k-row" style={{ gap: 12, flexWrap: 'nowrap' }}>
              <Meter disabled={disabled} label={t('editor.inspector.water')} value={entry.liquid} max={entry.maxLiquid} tone="water" onChange={(v) => set('liquid', v)} />
              <button type="button" className="k-link" disabled={disabled || entry.liquid >= entry.maxLiquid} onClick={() => set('liquid', entry.maxLiquid)}>{t('editor.inspector.fill')}</button>
            </span>
          </Row>
        )}
      </dl>

      <Stats entry={entry} />

      <footer className="ke-insp-foot">
        <span className="k-row" style={{ gap: 8 }}>
          {onDuplicate && <Button disabled={disabled} size="s" onClick={onDuplicate} title={`${t('editor.inspector.duplicateHint')} (Ctrl+D)`} data-deck-id="item-duplicate">{t('editor.inspector.duplicate')}</Button>}
          {onRemove && <Button disabled={disabled} size="s" variant="danger" onClick={onRemove} title="Delete" data-deck-id="item-remove">{t('editor.common.remove')}</Button>}
        </span>
      </footer>
    </>
  );
}

/** Armour, damage and attribute lines, then the upgrade levels (applied ones lit). */
function Stats({ entry }) {
  if (!temEstatisticas(entry.itemId)) return null;
  const lvl = entry.level;
  const attrs = atributosDe(entry.itemId, lvl);
  // the game's vector always has five places; how many the item takes is its rarity
  const cap = entry.maxUpgrades ?? 0;
  const ups = melhoriasDe(entry.itemId, lvl, entry.upgrades ?? 0).filter((m) => m.pos < cap);
  if (!attrs.length && !ups.length) return null;
  const armour = armaduraDe(entry.itemId, lvl);
  const dmg = danoDe(entry.itemId, lvl);
  const unknown = [...attrs, ...ups.flatMap((m) => m.linhas)].some((l) => l.valor === null);
  const Line = ({ valor, nome }) => <><span className="k-mono ke-stat-v">{valor ?? '—'}</span><span className="ke-stat-n">{nome}</span></>;
  return (
    <section className="ke-stats">
      <h3 className="k-label">{t('editor.inspector.attributes')}</h3>
      <div className="ke-stat-grid">
        {armour && <><Line valor={armour.fisica} nome={t('editor.inspector.physicalArmour')} /><Line valor={armour.magica} nome={t('editor.inspector.magicalArmour')} /></>}
        {dmg && dmg.map((d, i) => <Line key={`d${i}`} valor={d.valor} nome={d.nome} />)}
        {attrs.map((l, i) => <Line key={i} {...l} />)}
      </div>
      {ups.length > 0 && (
        <>
          <h3 className="k-label">{t('editor.common.upgrades')}</h3>
          <ol className="ke-ups">
            {ups.map((m) => (
              <li key={m.nivel} className={m.aplicada ? 'on' : ''}>
                <span className="ke-ups-lv"><i className="ke-mini-dia" />{t('editor.common.levelN', { n: m.nivel })}{m.ganho ? <span className="k-mono k-muted"> +{m.ganho.fisica}/+{m.ganho.magica}</span> : null}</span>
                <span className="ke-stat-grid">
                  {m.armadura && <Line valor={`+${m.armadura.valor}`} nome={m.armadura.nome} />}
                  {m.dano && <Line valor={`+${m.dano.valor}`} nome={m.dano.nome} />}
                  {m.linhas.map((l, i) => <Line key={i} {...l} />)}
                </span>
                {m.no !== null && skills.nodes[m.no] && <span className="ke-note">{t('editor.inspector.raisesSkill', { no: skillName(m.no) })}</span>}
              </li>
            ))}
          </ol>
        </>
      )}
      {unknown && <span className="ke-note warn">{t('editor.inspector.unknownLines')}</span>}
    </section>
  );
}
