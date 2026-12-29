import type { SentrySettings } from '../../loader-config/ui/loader-settings'
import { Card } from '../../ui-resources/show-card'
import { ModuleEnabledRow, SettingSwitch, SettingsRow, Toggle } from '../../ui-resources/edit-setting'
import { postRequest } from '../../transport/ui/send-host-command'
import { useEffect, useMemo, useRef, useState } from 'react'
import { useI18n } from '../../ui-resources/i18n'

export const SENTRY_CONSENT_VERSION = 2

export const DEFAULT_SENTRY_SETTINGS: SentrySettings = {
  enabled: false,
  consentVersion: 0,
  categories: {
    applicationErrors: true,
    modStartupErrors: true,
    updateFailures: true,
    selectedWarnings: true,
  },
}

export type ShroudForgeWelcomeMod = { id: string; name: string }

export const SHROUDFORGE_WELCOME_MODS: readonly ShroudForgeWelcomeMod[] = [
  { id: 'crafting-essentials', name: 'Crafting Essentials' },
  { id: 'survival', name: 'Survival' },
  { id: 'unlimited-flight', name: 'Unlimited Flight' },
  { id: 'unlock-blueprints', name: 'Unlock Blueprints' },
  { id: 'world-editor', name: 'World Editor' },
]

const categories = [
  ['applicationErrors', 'settings.modules.sentry.applicationErrors', 'settings.modules.sentry.applicationErrorsHint'],
  ['modStartupErrors', 'settings.modules.sentry.modStartupErrors', 'settings.modules.sentry.modStartupErrorsHint'],
  ['updateFailures', 'settings.modules.sentry.updateFailures', 'settings.modules.sentry.updateFailuresHint'],
  ['selectedWarnings', 'settings.modules.sentry.selectedWarnings', 'settings.modules.sentry.selectedWarningsHint'],
] as const

export function saveSentrySettings(value: SentrySettings, target: 'local' | 'server') {
  return postRequest('save-setting', {
    scope: 'module',
    module: 'sentry',
    key: 'settings',
    target,
    value,
  })
}

export function SentryModuleSettings({
  value,
  remote,
  authenticated,
  target,
}: {
  value: SentrySettings | undefined
  remote: boolean
  authenticated: boolean
  target: 'local' | 'server'
}) {
  const { t } = useI18n()
  const current = useMemo<SentrySettings>(() => ({
    enabled: value?.enabled ?? DEFAULT_SENTRY_SETTINGS.enabled,
    consentVersion: value?.consentVersion ?? DEFAULT_SENTRY_SETTINGS.consentVersion,
    categories: {
      applicationErrors: value?.categories.applicationErrors ?? DEFAULT_SENTRY_SETTINGS.categories.applicationErrors,
      modStartupErrors: value?.categories.modStartupErrors ?? DEFAULT_SENTRY_SETTINGS.categories.modStartupErrors,
      updateFailures: value?.categories.updateFailures ?? DEFAULT_SENTRY_SETTINGS.categories.updateFailures,
      selectedWarnings: value?.categories.selectedWarnings ?? DEFAULT_SENTRY_SETTINGS.categories.selectedWarnings,
    },
  }), [
    value?.enabled,
    value?.consentVersion,
    value?.categories.applicationErrors,
    value?.categories.modStartupErrors,
    value?.categories.updateFailures,
    value?.categories.selectedWarnings,
  ])
  const [draft, setDraft] = useState(current)
  const [saving, setSaving] = useState(false)
  const pending = useRef<{ requestId: string; previous: SentrySettings } | null>(null)

  useEffect(() => setDraft(current), [current])
  useEffect(() => {
    const onResult = (event: Event) => {
      const result = (event as CustomEvent<{ requestId: string; success: boolean }>).detail
      if (!pending.current || result.requestId !== pending.current.requestId) return
      if (!result.success) setDraft(pending.current.previous)
      pending.current = null
      setSaving(false)
    }
    window.addEventListener('shroudforge-command-result', onResult)
    return () => window.removeEventListener('shroudforge-command-result', onResult)
  }, [])

  const save = (next: SentrySettings) => {
    if (saving || next.consentVersion !== SENTRY_CONSENT_VERSION) return
    const previous = draft
    setDraft(next)
    const requestId = saveSentrySettings(next, target)
    pending.current = { requestId, previous }
    setSaving(true)
  }

  const canEdit = !remote || authenticated
  return (
    <Card title={t('settings.modules.sentry.title')}>
      <p className="hint settings-module-description">
        {t('settings.modules.sentry.description')}
      </p>
      <ModuleEnabledRow
        label={t('settings.modules.sentry.enabled')}
        enabled={draft.enabled}
        disabled={!canEdit || saving || draft.consentVersion !== SENTRY_CONSENT_VERSION}
        onChange={(enabled) => save({ ...draft, enabled })}
      />
      {categories.map(([key, label, detail]) => (
        <SettingsRow
          key={key}
          label={t(label)}
          detail={t(detail)}
          control={
            <SettingSwitch
              label={t(label)}
              checked={draft.categories[key]}
              disabled={!canEdit || saving || draft.consentVersion !== SENTRY_CONSENT_VERSION}
              onChange={(checked) => save({
                ...draft,
                categories: { ...draft.categories, [key]: checked },
              })}
            />
          }
        />
      ))}
      {remote && !authenticated && (
        <p className="builder-notice warning" role="status">
          {t('settings.modules.sentry.remoteAdminRequired')}
        </p>
      )}
    </Card>
  )
}

export function SentryConsentDialog({
  page,
  value,
  target,
  saveTarget,
  canInstallMods,
  installedModIds,
  onSave,
  onSaved,
  onFinishMods,
  onInstallMods,
}: {
  page: 'consent' | 'mods'
  value: SentrySettings
  target: 'client' | 'server'
  saveTarget: 'local' | 'server'
  canInstallMods: boolean
  installedModIds: readonly string[]
  onSave(value: SentrySettings, target: 'local' | 'server'): string
  onSaved(value: SentrySettings): void
  onFinishMods(): void
  onInstallMods(mods: readonly ShroudForgeWelcomeMod[]): void
}) {
  const { t } = useI18n()
  const installedMods = new Set(installedModIds)
  const savedCategories = useMemo(() => ({ ...value.categories }), [
    value.categories.applicationErrors,
    value.categories.modStartupErrors,
    value.categories.updateFailures,
    value.categories.selectedWarnings,
  ])
  const [draft, setDraft] = useState(savedCategories)
  const [selectedMods, setSelectedMods] = useState<string[]>(() =>
    SHROUDFORGE_WELCOME_MODS.map((mod) => mod.id),
  )
  const [saving, setSaving] = useState(false)
  const pending = useRef<{ requestId: string; value: SentrySettings } | null>(null)
  const onSavedRef = useRef(onSaved)
  onSavedRef.current = onSaved

  useEffect(() => setDraft(savedCategories), [savedCategories])
  useEffect(() => {
    const onResult = (event: Event) => {
      const result = (event as CustomEvent<{ requestId: string; success: boolean }>).detail
      if (!pending.current || result.requestId !== pending.current.requestId) return
      if (result.success) onSavedRef.current(pending.current.value)
      pending.current = null
      setSaving(false)
    }
    window.addEventListener('shroudforge-command-result', onResult)
    return () => window.removeEventListener('shroudforge-command-result', onResult)
  }, [])

  const submit = (enabled: boolean) => {
    if (saving) return
    const next: SentrySettings = {
      enabled,
      consentVersion: SENTRY_CONSENT_VERSION,
      categories: enabled
        ? draft
        : {
            applicationErrors: false,
            modStartupErrors: false,
            updateFailures: false,
            selectedWarnings: false,
          },
    }
    const requestId = onSave(next, saveTarget)
    pending.current = { requestId, value: next }
    setSaving(true)
  }
  const selectedInstallableMods = SHROUDFORGE_WELCOME_MODS.filter(
    (mod) => selectedMods.includes(mod.id) && !installedMods.has(mod.id),
  )

  return (
    <div className="overlay server-admin-overlay sentry-consent-overlay" role="presentation">
      <section className="modal server-admin-modal sentry-consent-modal" role="dialog" aria-modal="true"
        aria-labelledby="sentry-consent-title" aria-describedby="sentry-consent-description">
        <header>
          <div>
            <small>SHROUDFORGE · {page === 'mods' ? 'MODS' : t('settings.modules.sentry.title')}</small>
            <h2 id="sentry-consent-title">
              {page === 'mods'
                ? t('shroudforgeMods.title')
                : t('sentryConsent.title', { target: t(`sentryConsent.target.${target}`) })}
            </h2>
          </div>
        </header>
        <div className="modal-body">
          {page === 'mods' ? (
            <>
              <p id="sentry-consent-description">{t('shroudforgeMods.description')}</p>
              <div className="sentry-consent-options">
                {SHROUDFORGE_WELCOME_MODS.map((mod) => (
                  <div key={mod.id}>
                    <Toggle
                      label={mod.name}
                      checked={selectedMods.includes(mod.id) && !installedMods.has(mod.id)}
                      disabled={installedMods.has(mod.id)}
                      onChange={(checked) => setSelectedMods((current) => checked
                        ? current.includes(mod.id) ? current : [...current, mod.id]
                        : current.filter((id) => id !== mod.id))}
                    />
                    {installedMods.has(mod.id) && (
                      <p className="hint">{t('shroudforgeMods.alreadyInstalled')}</p>
                    )}
                  </div>
                ))}
              </div>
              {!canInstallMods && selectedInstallableMods.length > 0 && (
                <p className="hint" role="status">{t('shroudforgeMods.updaterUnavailable')}</p>
              )}
              <div className="remote-admin-actions">
                <button className="button ghost" type="button" onClick={onFinishMods}>
                  {t('sentryConsent.noThanks')}
                </button>
                <button className="button" type="button"
                  disabled={!canInstallMods || selectedInstallableMods.length === 0}
                  onClick={() => onInstallMods(selectedInstallableMods)}>
                  {t('shroudforgeMods.install')}
                </button>
              </div>
            </>
          ) : (
            <>
              <p id="sentry-consent-description">{t('sentryConsent.description')}</p>
              <p className="hint sentry-consent-log-context">{t('sentryConsent.logContext')}</p>
              <div className="sentry-consent-options">
                {categories.map(([key, label, detail]) => (
                  <div key={key}>
                    <Toggle
                      label={t(label)}
                      checked={draft[key]}
                      disabled={saving}
                      onChange={(checked) => setDraft((current) => ({ ...current, [key]: checked }))}
                    />
                    <p className="hint">{t(detail)}</p>
                  </div>
                ))}
              </div>
              <button type="button" className="button ghost sentry-privacy-link"
                onClick={() => postRequest('open-url', { url: 'https://shroudedit.com/legal/privacy' })}>
                {t('sentryConsent.privacy')}
              </button>
              <div className="remote-admin-actions">
                <button className="button ghost" type="button" disabled={saving}
                  onClick={() => submit(false)}>{t('sentryConsent.noThanks')}</button>
                <button className="button" type="button" disabled={saving}
                  onClick={() => submit(true)}>{t('sentryConsent.enable')}</button>
              </div>
            </>
          )}
        </div>
      </section>
    </div>
  )
}
