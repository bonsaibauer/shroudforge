import { useI18n } from '../../../ui-resources/i18n'
import { Icon } from '../../../ui-resources/show-icon'
import { Segmented } from '../../../ui-resources/choose-segment'
import { themeIds, type ThemeId, type ThemeTarget } from './theme-types'
import './styles.css'

function ThemePreview({ theme }: { theme: ThemeId }) {
  return <span className={`theme-preview theme-preview-${theme}`} aria-hidden="true" />
}

export function ThemesSettings({
  target,
  selected,
  onTargetChange,
  onThemeChange,
}: {
  target: ThemeTarget
  selected: ThemeId
  onTargetChange(target: ThemeTarget): void
  onThemeChange(theme: ThemeId): void
}) {
  const { t } = useI18n()
  return (
    <div className={`themes-page themes-page-${target}`}>
      <p className="hint">{t('themes.description')}</p>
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
        {themeIds.map((theme) => {
          const labelKey = `themes.${theme}` as const
          const descriptionKey = `themes.${theme}Description` as const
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
    </div>
  )
}
