import { useContext } from 'react'
import { SaveContext } from './api/hooks'
import { Card } from '../../ui-resources/show-card'
import { useI18n } from '../../ui-resources/i18n'

export function ProfileSaves() {
  const snapshot = useContext(SaveContext)
  const { t } = useI18n()
  const profiles = snapshot?.clientProfiles
  if (!profiles) return <Card title={t('clientProfiles.title')}><p className="hint">{t('saveEditor.profiles.description')}</p></Card>
  const busy = snapshot.gameRunning || snapshot.updateQueue?.run?.state === 'running'
  const request = (action: 'manage' | 'select', profile = profiles.active) => window.dispatchEvent(new CustomEvent('shroudforge-client-profile-action', { detail: { action, profile, installationId: snapshot.installationId } }))
  return <Card title={t('clientProfiles.title')} actions={<button className="button ghost" disabled={busy} onClick={() => request('manage')}>{t('clientProfiles.manage')}</button>}>
    <p className="hint">{t('saveEditor.profiles.description')}</p>
    <div className="settings-module-list">{profiles.entries.map(entry => <section key={entry.id} className="settings-module">
      <header><div><h3>{entry.name}</h3></div><button className={`button ${entry.id === profiles.active ? 'ghost' : ''}`}
        aria-pressed={entry.id === profiles.active} disabled={busy || entry.id === profiles.active} onClick={() => request('select', entry.id)}>
        {entry.id === profiles.active ? t('common.active') : t('clientProfiles.select')}</button></header>
    </section>)}</div>
  </Card>
}
