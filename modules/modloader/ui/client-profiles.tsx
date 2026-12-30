import { useEffect, useRef, useState, type ReactNode } from 'react'
import { useI18n } from '../../ui-resources/i18n'
import type { Snapshot } from './ui-snapshot'
import type { DesktopTargets } from './desktop'
import { canLeaveSaveEditor } from '../../save-editor/ui/editor/kiln/pending'

export type ClientProfileState = { active: string; revision: number; entries: { id: string; name: string; vanillaClient?: boolean }[] }
type Invoke = <T>(name: string, args?: Record<string, unknown>) => Promise<T>

export function ClientProfiles({ targets, snapshot, invoke, children }: {
  targets: DesktopTargets
  snapshot: Snapshot
  invoke: Invoke
  children?: (profilePicker: ReactNode) => ReactNode
}) {
  const { t } = useI18n()
  const profiles = snapshot.clientProfiles ?? { active: 'default', revision: 0, entries: [{ id: 'default', name: 'Profil 1' }] }
  const [dialog, setDialog] = useState(false)
  const [selected, setSelected] = useState(profiles.active)
  const [name, setName] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const mounted = useRef(true)
  useEffect(() => { mounted.current = true; return () => { mounted.current = false } }, [])
  const active = targets.entries[targets.index]
  const disabled = busy || snapshot.gameRunning === true || snapshot.updateQueue?.run?.state === 'running'
  const change = async (action: string, profile = selected, profileName = name) => {
    if (disabled) return
    if (action === 'select' && profile !== profiles.active && !canLeaveSaveEditor()) return
    setBusy(true)
    try {
      await invoke<Snapshot>('client_profile', { id: active.id, action, profile, name: profileName })
      if (!mounted.current) return
      await targets.choose(active.id, true)
      setDialog(false)
      setError('')
    } catch (reason) { setError(String(reason)); setDialog(true) }
    finally { setBusy(false) }
  }
  const manage = () => {
    setSelected(profiles.active)
    setName(profiles.entries.find(entry => entry.id === profiles.active)?.name ?? '')
    setError('')
    setDialog(true)
  }
  useEffect(() => {
    if (!children) return
    const request = (event: Event) => {
      const { action, profile, installationId } = (event as CustomEvent).detail
      if (installationId !== snapshot.installationId || disabled) return
      if (action === 'manage') manage()
      else if (['select', 'create', 'copy', 'rename', 'delete', 'mode'].includes(action) && profiles.entries.some(entry => entry.id === profile)) {
        void change(action, profile, typeof (event as CustomEvent).detail.name === 'string' ? (event as CustomEvent).detail.name : '')
      } else if (['create', 'copy'].includes(action)) {
        void change(action, profiles.active, typeof (event as CustomEvent).detail.name === 'string' ? (event as CustomEvent).detail.name : '')
      }
    }
    window.addEventListener('shroudforge-client-profile-action', request)
    return () => window.removeEventListener('shroudforge-client-profile-action', request)
  }, [snapshot.installationId, profiles, disabled, name, children])
  return <>
    {children ? children(
      <button type="button" className="button" disabled={disabled || profiles.entries.length >= 64}
        onClick={() => void change('create', profiles.active, `Profil ${profiles.entries.length + 1}`)}>
        {t('clientProfiles.new')}
      </button>,
    ) : <select className="installation-picker" value={`profile:${profiles.active}`} aria-label={t('clientProfiles.title')}
      title={active.root} onChange={event => {
        const value = event.target.value
        if (value === 'manage') manage()
        else if (value === 'local') targets.addLocal()
        else if (value === 'runtime-p2p') targets.chooseRuntime()
        else if (value.startsWith('profile:')) void change('select', value.slice(8))
        else void targets.choose(value)
      }}>
      {profiles.entries.map(entry => <option key={entry.id} value={`profile:${entry.id}`} disabled={disabled && entry.id !== profiles.active}>{entry.name}</option>)}
      <option value="manage" disabled={disabled}>+ {t('clientProfiles.manage')}</option>
      <option value="runtime-p2p">{t('serverRuntime.option')}</option>
      {targets.entries.filter(entry => !entry.server && entry.id !== active.id).map(entry =>
        <option key={entry.id} value={entry.id}>{entry.root}</option>)}
      <option value="local">+ {t('updater.root.choose')}</option>
    </select>}
    {dialog && <div className="overlay"><section className="modal server-admin-modal" role="dialog" aria-modal="true" aria-labelledby="client-profile-title">
      <header><h2 id="client-profile-title">{t('clientProfiles.title')}</h2></header>
      <div className="modal-body">
        <p>{t('clientProfiles.hint')}</p>
        <label>{t('clientProfiles.title')}<select value={selected} disabled={busy} onChange={event => {
          setSelected(event.target.value)
          setName(profiles.entries.find(entry => entry.id === event.target.value)?.name ?? '')
        }}>{profiles.entries.map(entry => <option key={entry.id} value={entry.id}>{entry.name}</option>)}</select></label>
        <label>{t('clientProfiles.name')}<input value={name} maxLength={80} disabled={busy} onChange={event => setName(event.target.value)} /></label>
        {error && <p role="alert" className="hint">{error}</p>}
        <div className="inline-actions">
          <button className="button" disabled={disabled || !name.trim()} onClick={() => change('create')}>{t('clientProfiles.new')}</button>
          <button className="button" disabled={disabled || !name.trim()} onClick={() => change('copy', profiles.active)}>{t('clientProfiles.copy')}</button>
          <button className="button" disabled={disabled || !name.trim()} onClick={() => change('rename')}>{t('clientProfiles.rename')}</button>
          <button className="button danger" disabled={disabled || selected === 'default' || selected === profiles.active} onClick={() => {
            if (window.confirm(t('clientProfiles.deleteConfirm'))) void change('delete')
          }}>{t('clientProfiles.delete')}</button>
        </div>
      </div>
      <footer><button className="button ghost" disabled={busy} onClick={() => setDialog(false)}>{t('common.close')}</button></footer>
    </section></div>}
  </>
}
