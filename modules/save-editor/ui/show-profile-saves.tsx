import { useContext, useState } from 'react'
import { SaveContext } from './api/hooks'
import { Card } from '../../ui-resources/show-card'
import { useI18n } from '../../ui-resources/i18n'

export function ProfileSaves() {
  const snapshot = useContext(SaveContext)
  const { t } = useI18n()
  const profiles = snapshot?.clientProfiles
  const [editing, setEditing] = useState<string | null>(null)
  const [name, setName] = useState('')
  if (!profiles) return <Card title={t('clientProfiles.title')}><p className="hint">{t('saveEditor.profiles.description')}</p></Card>
  const busy = snapshot.gameRunning || snapshot.updateQueue?.run?.state === 'running'
  const request = (action: string, profile = profiles.active, value?: string) => window.dispatchEvent(new CustomEvent('shroudforge-client-profile-action', { detail: { action, profile, name: value, installationId: snapshot.installationId } }))
  const create = () => request('create', profiles.active, `Profil ${profiles.entries.length + 1}`)
  return <Card title={t('clientProfiles.title')} actions={<button className="button" disabled={busy || profiles.entries.length >= 64} onClick={create}>{t('clientProfiles.new')}</button>}>
    <p className="hint">{t('saveEditor.profiles.description')}</p>
    <div className="sf-profile-table" role="table" aria-label={t('clientProfiles.title')}>
      <div className="sf-profile-table-head" role="row"><span role="columnheader">{t('clientProfiles.name')}</span><span role="columnheader">{t('play.gameMode')}</span><span role="columnheader">{t('clientProfiles.manage')}</span></div>
      {profiles.entries.map(entry => <div className={`sf-profile-row${entry.id === profiles.active ? ' active' : ''}`} role="row" key={entry.id}>
        <div className="sf-profile-name" role="cell">
          {editing === entry.id ? <form onSubmit={event => { event.preventDefault(); if (name.trim()) request('rename', entry.id, name.trim()); setEditing(null) }}>
            <input autoFocus maxLength={80} value={name} onChange={event => setName(event.target.value)} aria-label={t('clientProfiles.name')} />
            <button className="button small" disabled={busy || !name.trim()}>{t('common.save')}</button>
            <button type="button" className="button ghost small" onClick={() => setEditing(null)}>{t('common.cancel')}</button>
          </form> : <button className="sf-profile-name-button" disabled={busy} onClick={() => { setEditing(entry.id); setName(entry.name) }}>{entry.name}</button>}
        </div>
        <div className="sf-profile-mode" role="cell" aria-label={t('play.gameMode')}>
          <button className={entry.vanillaClient ? '' : 'active'} aria-pressed={!entry.vanillaClient} disabled={busy} onClick={() => request('mode', entry.id, 'mods')}>{t('play.withActiveMods')}</button>
          <button className={entry.vanillaClient ? 'active' : ''} aria-pressed={!!entry.vanillaClient} disabled={busy} onClick={() => request('mode', entry.id, 'vanilla')}>{t('vanilla.button')}</button>
        </div>
        <div className="sf-profile-actions" role="cell">
          <button className="button ghost small" disabled={busy || entry.id === profiles.active} onClick={() => request('select', entry.id)}>{t('clientProfiles.select')}</button>
          <button className="button ghost small" disabled={busy || profiles.entries.length >= 64} onClick={() => request('copy', entry.id, `${entry.name} (Kopie)`)}>{t('clientProfiles.copy')}</button>
          <button className="button danger small" disabled={busy || entry.id === 'default' || entry.id === profiles.active} onClick={() => {
            if (window.confirm(t('clientProfiles.deleteConfirm'))) request('delete', entry.id)
          }}>{t('clientProfiles.delete')}</button>
        </div>
      </div>)}
    </div>
  </Card>
}
