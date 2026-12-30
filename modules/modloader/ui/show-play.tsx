import { useEffect, useRef, type ReactNode } from 'react'
import { useI18n } from '../../ui-resources/i18n'
import { Icon } from '../../ui-resources/show-icon'
import type { Catalog, UpdaterCommand } from '../../updater/ui/update-types'
import { CatalogIcon } from '../../updater/ui/show-catalog-icon'
import type { ThemeId } from './themes/theme-types'
import hammer from '../../../assets/shroudedit-hammer.png'

export function PlayTransitionOverlay({ leaving, theme }: { leaving: boolean; theme: ThemeId }) {
  return <div className={`play-transition-overlay${leaving ? ' is-leaving' : ''}`} data-theme={theme} aria-hidden="true">
    <div className="play-transition-emblem"><img src={hammer} alt="" draggable={false} /></div>
    <div className="play-transition-wordmark"><strong>ShroudForge</strong><small>Modloader</small></div>
  </div>
}

export function PlayPage({
  catalog,
  profilePicker,
  playOptions,
  notices,
  launchControls,
  setupMenu = false,
  openInstalled,
  openDiscover,
  openUpdates,
  catalogEnabled,
  onUpdaterCommand,
}: {
  catalog?: Catalog
  profilePicker?: ReactNode
  playOptions: ReactNode
  notices?: ReactNode
  launchControls: ReactNode
  setupMenu?: boolean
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
      <div className={`play-hero${setupMenu ? ' play-setup-hero' : ''}`}>
        {notices}
        <header className="play-intro">
          {setupMenu ? <>
            <div className="setup-menu-emblem"><img src={hammer} alt="" aria-hidden="true" /></div>
            <p className="play-eyebrow">ShroudForge</p>
            <h1>{t('desktop.choose')}</h1>
            <p className="play-subtitle">{t('play.subtitle')}</p>
          </> : <>
            <p className="play-eyebrow">{t('play.eyebrow')}</p>
            <h1>{t('play.title')}</h1>
            <p className="play-subtitle">{t('play.subtitle')}</p>
          </>}
        </header>
        <div className="play-actions">
          <div className={`play-start-card${setupMenu ? ' setup-menu-card' : ''}`}>
            {!setupMenu && <span className="play-runtime-title">Enshrouded</span>}{launchControls}
          </div>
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
      </div>
      <div className="play-options-grid">
        {profilePicker && <div className="play-option">
          <Icon name="users" />
          {profilePicker}
        </div>}
        <div className="play-option">
          <Icon name="launcher-play" />
          <div className="play-option-content"><h2>{t('play.gameMode')}</h2>{playOptions}</div>
        </div>
      </div>
      <section className="play-mods" aria-labelledby="play-mods-title">
        <header>
          <h2 id="play-mods-title">{t('play.recommendedMods')}</h2>
          <button type="button" className="play-text-link" disabled={!openDiscover} onClick={() => openDiscover?.()}>
            {t('play.allMods')}<Icon name="chevron" />
          </button>
        </header>
        {recommendations.length > 0 ? <div className="play-recommendations">
          {recommendations.map(mod => <button type="button" className="play-mod-card" key={mod.id}
            disabled={!openDiscover} onClick={() => openDiscover?.(mod.id)}>
            <CatalogIcon url={mod.gallery[0] === mod.iconUrl ? undefined : mod.gallery[0]} className="play-catalog-art"
              fallback={<CatalogIcon url={mod.iconUrl} className="play-catalog-icon" fallback={<Icon name="launcher-layers" />} />} />
            <span className="play-catalog-copy"><strong>{mod.name}</strong><small>{mod.summary}</small></span>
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
    </div>
  )
}
