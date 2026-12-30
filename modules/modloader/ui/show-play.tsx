import { useEffect, useRef, type ReactNode } from 'react'
import { useI18n } from '../../ui-resources/i18n'
import { Icon } from '../../ui-resources/show-icon'
import { ModIcon } from './show-mod-icon'
import type { ModInfo } from './mod-types'
import type { Catalog, UpdaterCommand } from '../../updater/ui/update-types'
import { CatalogIcon } from '../../updater/ui/show-catalog-icon'

export function PlayPage({
  mods,
  catalog,
  playOptions,
  launchControls,
  selectMod,
  openInstalled,
  openDiscover,
  openUpdates,
  catalogEnabled,
  onUpdaterCommand,
}: {
  mods: ModInfo[]
  catalog?: Catalog
  playOptions: ReactNode
  launchControls: ReactNode
  selectMod(id: string): void
  openInstalled?: () => void
  openDiscover?: (projectId?: string) => void
  openUpdates?: () => void
  catalogEnabled: boolean
  onUpdaterCommand: UpdaterCommand
}) {
  const { t } = useI18n()
  const catalogRequested = useRef(false)
  useEffect(() => {
    if (!catalogEnabled || !openDiscover || catalogRequested.current || (catalog && catalog.state !== 'idle')) return
    catalogRequested.current = true
    onUpdaterCommand('search-catalog', {
      query: '', projectType: 'mod', loader: [], category: [], gameVersion: [], environment: [],
      sort: 'relevance', page: 1, limit: 20,
    })
  }, [catalogEnabled, catalog, openDiscover, onUpdaterCommand])
  const recommendations = (catalog?.items ?? []).filter(item => item.projectType === 'mod').slice(0, 4)
  return (
    <div className="play-page">
      <svg width="0" height="0" style={{ position: 'absolute' }} aria-hidden="true" focusable="false">
        <defs>
          <linearGradient id="play-action-metal" x1="0" y1="0" x2="0.35" y2="1">
            <stop stopColor="var(--sf-metal-light, currentColor)" />
            <stop offset=".45" stopColor="var(--sf-metal-mid, currentColor)" />
            <stop offset="1" stopColor="var(--sf-metal-shadow, currentColor)" />
          </linearGradient>
        </defs>
      </svg>
      <header className="play-intro">
        <p className="play-eyebrow">{t('play.eyebrow')}</p>
        <h1>{t('play.title')}</h1>
        <p className="play-subtitle">{t('play.subtitle')}</p>
      </header>
      <div className="play-actions">
        <div className="play-start-card"><span className="play-runtime-title">Enshrouded</span>{launchControls}</div>
        <button type="button" className="play-action" disabled={!openInstalled} onClick={openInstalled}>
          <Icon name="launcher-layers" />
          <span><strong>{t('play.manageMods')}</strong><small>{t('play.modsDescription')}</small></span>
          <Icon name="chevron" />
        </button>
        <button type="button" className="play-action" disabled={!openUpdates} onClick={openUpdates}>
          <Icon name="launcher-updates" />
          <span><strong>{t('play.checkUpdates')}</strong><small>{t('play.updatesDescription')}</small></span>
          <Icon name="chevron" />
        </button>
      </div>
      <section className="play-mods" aria-labelledby="play-mods-title">
        <header>
          <h2 id="play-mods-title">{t('play.recommendedMods')}</h2>
          <button type="button" className="play-text-link" disabled={!openDiscover} onClick={() => openDiscover?.()}>
            {t('play.allMods')}<Icon name="chevron" />
          </button>
        </header>
        {recommendations.length > 0 ? <div className="play-mod-grid play-recommendations">
          {recommendations.map(mod => <button type="button" className="play-mod-card play-catalog-card" key={mod.id}
            disabled={!openDiscover} onClick={() => openDiscover?.(mod.id)}>
            <CatalogIcon url={mod.gallery[0] || mod.iconUrl} className="play-catalog-art" />
            <span><strong>{mod.name}</strong><small>{mod.summary}</small></span>
            <Icon name="chevron" />
          </button>)}
        </div> : <button type="button" className="play-action play-catalog-empty" disabled={!openDiscover} onClick={() => openDiscover?.()}>
          <Icon name="launcher-compass" /><span><strong>{t('nav.discover')}</strong><small>{t(
            catalog?.state === 'loading' ? 'discover.catalog.loading' :
              catalog?.state === 'ready' ? 'discover.empty.noResults' : 'discover.empty.text',
          )}</small></span>
          <Icon name="chevron" />
        </button>}
      </section>
      <section className="play-options" aria-label={`${t('vanilla.enable')} / ${t('vanilla.button')}`}>
        <Icon name="launcher-play" />
        <div><h2>{t('play.gameMode')}</h2>{playOptions}</div>
      </section>
      <section className="play-mods" aria-labelledby="play-installed-title">
        <header><h2 id="play-installed-title">{t('play.modsTitle')}</h2></header>
        {mods.length > 0 ? <div className="play-mod-grid">
          {mods.slice(0, 6).map(mod => (
            <button type="button" className="play-mod-card" key={mod.instanceKey ?? mod.id}
              onClick={() => selectMod(mod.instanceKey ?? mod.id)} disabled={!openInstalled}>
              <ModIcon mod={mod} variant="list" />
              <span><strong>{mod.name}</strong><small>{mod.version}</small></span>
              <Icon name="chevron" />
            </button>
          ))}
        </div> : <div className="play-empty">
          <Icon name="installed" />
          <div><h3>{t('installed.empty.title')}</h3><p>{t('installed.empty.text')}</p></div>
        </div>}
      </section>
    </div>
  )
}
