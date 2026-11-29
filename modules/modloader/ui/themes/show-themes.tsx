import type React from 'react'
import { useI18n } from '../../../ui-resources/i18n'
import { PageHeader } from '../../../ui-resources/show-page-header'
import { Icon } from '../../../ui-resources/show-icon'
import { Segmented } from '../../../ui-resources/choose-segment'
import type { ThemeId, ThemeTarget } from './theme-types'
import './styles.css'

const clientThemes: ThemeId[] = ['standard', 'flameborn']
const serverThemes: ThemeId[] = ['standard', 'frostwing']

function ThemePreview({ theme }: { theme: ThemeId }) {
  if (theme === 'standard') return <span className="theme-preview theme-preview-standard" aria-hidden="true" />
  const particles = Array.from({ length: 18 }, (_, index) => index)
  return (
    <span className={`theme-preview theme-preview-${theme}`} aria-hidden="true">
      <span className="theme-preview-glow" />
      {particles.map((index) => (
        <span
          className="theme-preview-particle"
          key={index}
          style={{
            '--particle-x': `${(index * 47 + 11) % 100}%`,
            '--particle-delay': `${-(index % 9) * 0.42}s`,
            '--particle-duration': `${3.8 + (index % 5) * 0.6}s`,
            '--particle-size': `${2 + (index % 3)}px`,
          } as React.CSSProperties}
        />
      ))}
    </span>
  )
}

export function ThemesPage({
  target,
  selected,
  christmasEnabled,
  onChristmasChange,
  onTargetChange,
  onThemeChange,
}: {
  target: ThemeTarget
  selected: ThemeId
  christmasEnabled: boolean
  onChristmasChange(enabled: boolean): void
  onTargetChange(target: ThemeTarget): void
  onThemeChange(theme: ThemeId): void
}) {
  const { t } = useI18n()
  const availableThemes = target === 'client' ? clientThemes : serverThemes
  return (
    <div className={`themes-page themes-page-${target}`}>
      <PageHeader
        eyebrow="SHROUDFORGE · THEMES"
        title={t('themes.title')}
        subtitle={t('themes.description')}
      />
      <div className="themes-target-control">
        <Segmented
          value={target}
          onChange={(value) => onTargetChange(value as ThemeTarget)}
          items={[
            ['client', t('settings.modules.serverTargetVisibility.clientTarget')],
            ['server', t('settings.modules.serverTargetVisibility.serverTarget')],
          ]}
        />
      </div>
      <div className="themes-section-heading">
        <div>
          <h2>{t('themes.choose')}</h2>
          <p>{t('themes.targetNote', { target: t(target === 'client' ? 'settings.modules.serverTargetVisibility.clientTarget' : 'settings.modules.serverTargetVisibility.serverTarget') })}</p>
        </div>
        <span className="themes-current-badge"><Icon name="category-sparkworks" /> {target === 'client' ? t('themes.clientSet') : t('themes.serverSet')}</span>
      </div>
      <div className="themes-grid">
        {availableThemes.map((theme) => {
          const labelKey = theme === 'standard' ? 'themes.standard' : theme === 'flameborn' ? 'themes.flameborn' : 'themes.frostwing'
          const descriptionKey = theme === 'standard' ? 'themes.standardDescription' : theme === 'flameborn' ? 'themes.flamebornDescription' : 'themes.frostwingDescription'
          const active = selected === theme
          return (
            <button
              className={`theme-card theme-card-${theme}${active ? ' is-selected' : ''}`}
              key={theme}
              type="button"
              aria-pressed={active}
              onClick={() => onThemeChange(theme)}
            >
              <ThemePreview theme={theme} />
              <span className="theme-card-copy">
                <span className="theme-card-title-row">
                  <strong>{t(labelKey)}</strong>
                  {active && <span className="theme-selected-mark"><Icon name="check" /> {t('themes.selected')}</span>}
                </span>
                <span className="theme-card-description">{t(descriptionKey)}</span>
              </span>
            </button>
          )
        })}
      </div>
      <label className="themes-christmas-setting">
        <span>
          <strong>{t('themes.christmas')}</strong>
          <small>{t('themes.christmasDescription')}</small>
        </span>
        <input
          className="settings-checkbox"
          type="checkbox"
          checked={christmasEnabled}
          onChange={(event) => onChristmasChange(event.currentTarget.checked)}
        />
      </label>
    </div>
  )
}
