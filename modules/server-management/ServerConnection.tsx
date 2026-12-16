import { useEffect, useState } from 'react'
import { useI18n } from '../ui-resources/i18n'
import { Segmented } from '../ui-resources/choose-segment'

const blank = {
  profileId: '', name: '', host: '', port: 22, protocol: 'sftp', user: '', directory: '/',
  fingerprint: '', allowPlaintext: false, implicitTls: false, privateKey: '', panelUrl: '', limitKib: 0, remember: false,
}
export type Profile = typeof blank
export type ServerOperation = 'check-release' | 'plan-queue' | 'plan-install' | 'plan-catalog'
export type CatalogSelection = { projectId: string; versionId?: string; modId?: string }
export type Status = { installed: boolean; version: string | null; build: string | null; mods: string[]; backups: string[]; recoveryRequired: boolean }
type Preview = {
  plan: { version: string; build: string; changes: string[]; removed: string[]; added: string[]; bytes: number }
  confirmation: string
  items: { title: string; version: string; repair?: boolean; previousVersion?: string; previousBuild?: number }[]
}
type Invoke = <T>(name: string, args?: Record<string, unknown>) => Promise<T>

export function ServerConnection({ invoke, close, initial, saved, onStatus, operation, catalog, ids }: {
  invoke: Invoke
  close: () => void
  initial?: Profile
  operation?: ServerOperation
  catalog?: CatalogSelection
  ids?: string[]
  saved: (id: string) => void
  onStatus: (server: Profile, status: Status) => void
}) {
  const { t } = useI18n()
  const [profiles, setProfiles] = useState<Profile[]>([])
  const [server, setServer] = useState(initial ?? blank)
  const [password, setPassword] = useState('')
  const [sha256, setSha256] = useState('')
  const [status, setStatus] = useState<Status>()
  const [preview, setPreview] = useState<Preview>()
  const [stopped, setStopped] = useState(false)
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  useEffect(() => {
    void invoke<Profile[]>('read_servers').then(setProfiles).catch(e => setError(String(e)))
  }, [invoke])
  const change = (patch: Partial<Profile>) => {
    setServer({ ...server, ...patch })
    setStatus(undefined)
    setPreview(undefined)
    setError('')
    setStopped(false)
    if ('host' in patch || 'user' in patch || 'protocol' in patch || 'port' in patch) setPassword('')
  }
  const run = async (action: ServerOperation | 'status' | 'import-mod' | 'pull-mods' | 'plan-mods' | 'plan' | 'upload' | 'save' | 'key' | 'panel') => {
    setPending(true)
    setError('')
    try {
      const result = await invoke<Status | Preview | { profileId: string } | string | null>('server_files', {
        action, server, catalog, ids, password: action === 'key' || action === 'panel' ? '' : password, sha256, stopped, confirmation: preview?.confirmation,
      })
      if (!result) return
      if (typeof result === 'string') { change({ privateKey: result }); return }
      if ('profileId' in result) {
        if (status) onStatus({ ...server, profileId: result.profileId }, status)
        saved(result.profileId)
      }
      else if ('plan' in result) setPreview(result)
      else {
        setStatus(result)
        onStatus(server, result)
        setPreview(undefined)
        if (action === 'pull-mods' || action === 'check-release' || action === 'upload') {
          window.__shroudforgeDesktopPost?.({ command: 'refresh' })
          close()
        }
      }
      setStopped(false)
    } catch (reason) { setError(String(reason)); setPreview(undefined); setStopped(false) }
    finally { setPending(false) }
  }
  return <div className="overlay" onKeyDownCapture={e => {
    if (e.key === 'Escape') { e.stopPropagation(); if (!pending) close() }
  }}>
    <section className="modal server-admin-modal" role="dialog" aria-modal="true" aria-labelledby="server-connection">
      <header><h2 id="server-connection">{operation ? t('updates.title') : t('nav.serverManagement')}</h2>
        <button disabled={pending} aria-label={t('common.close')} onClick={close}>×</button></header>
      <div className="modal-body">
        {operation && !preview && <fieldset className="connection-fields" disabled={pending}>
          <p>{server.name} ? {server.host}</p>
          <label>{t('discover.server.password.title')}
            <input type="password" autoComplete="off" value={password} onChange={e => setPassword(e.target.value)} />
          </label>
        </fieldset>}
        {!operation && !preview && <fieldset className="connection-fields" disabled={pending}>
          {profiles.length > 0 && <select aria-label={t('desktop.server')} value={profiles.findIndex(p => p.profileId === server.profileId)}
            onChange={e => change(profiles[Number(e.target.value)] ?? blank)}>
            <option value={-1}>+ {t('desktop.server')}</option>
            {profiles.map((p, i) => <option key={i} value={i}>{p.name}</option>)}
          </select>}
          <Segmented value={server.protocol} items={[['sftp','SFTP'],['ftps','FTPS'],['ftp','FTP']]}
            onChange={protocol => change({ protocol, port: protocol === 'sftp' ? 22 : 21, allowPlaintext: false, fingerprint: '', privateKey: '', implicitTls: false, remember: false })} />
          {server.protocol === 'ftp' && <label><input type="checkbox" checked={server.allowPlaintext}
            onChange={e => change({ allowPlaintext: e.target.checked })} /> {t('connection.plain')}</label>}
          {(['name','host','port','user','directory','fingerprint'] as const).map(key =>
            key === 'fingerprint' && server.protocol !== 'sftp' ? null :
            <label key={key}>{t(`connection.${key}`)}
              <input value={server[key]} type={key === 'port' ? 'number' : 'text'}
                onChange={e => change({ [key]: key === 'port' ? Number(e.target.value) : e.target.value })} />
            </label>)}
          <label>{t('discover.server.password.title')}
            <input type="password" autoComplete="off" value={password} onChange={e => { setPassword(e.target.value); setStatus(undefined) }} />
          </label>
          <label><input type="checkbox" checked={server.remember} onChange={e => setServer({ ...server, remember: e.target.checked })} /> {t('connection.remember')}</label>
          <details>
            <summary>{t('connection.advanced')}</summary>
            {server.protocol === 'ftps' && <label><input type="checkbox" checked={server.implicitTls}
              onChange={e => change({ implicitTls: e.target.checked, port: e.target.checked ? 990 : 21 })} /> {t('connection.implicit')}</label>}
            {server.protocol === 'sftp' && <div className="storage-path-row">
              <input aria-label={t('connection.key')} readOnly value={server.privateKey} placeholder={t('connection.key')} />
              <button className="button secondary" onClick={() => run('key')}>{t('settings.paths.browse')}</button>
              {server.privateKey && <button className="button ghost" onClick={() => change({ privateKey: '' })}>{t('mod.remove')}</button>}
            </div>}
            <label>{t('connection.panel')}<input type="url" placeholder="https://" value={server.panelUrl}
              onChange={e => change({ panelUrl: e.target.value })} /></label>
            <label>{t('connection.limit')}<input type="number" min="0" max="1048576" value={server.limitKib}
              onChange={e => change({ limitKib: Number(e.target.value) })} /></label>
          </details>
          <div className="inline-actions">
            {server.panelUrl && <button className="button ghost" onClick={() => run('panel')}>{t('connection.panel')}</button>}
            <button className="button" onClick={() => run('status')}>{t('connection.test')}</button>
            {status && <button className="button ghost" onClick={() => run('save')}>{t('common.save')}</button>}
          </div>
        </fieldset>}
        {status && !preview && <>
          <p>ShroudForge · {status.version ?? '—'} {status.build} · {status.mods.length} {t('updates.mods')}</p>
          {status.recoveryRequired && <p role="alert">{t('connection.recovery')} · shroudforge/.upload/plan.json</p>}
          <details><summary>{t('nav.installed')}</summary>{status.mods.map(m => <p key={m}>{m}</p>)}</details>
          {!status.recoveryRequired && profiles.some(p => p.profileId === server.profileId) && <div className="inline-actions">
            <button disabled={pending} className="button secondary" onClick={() => run('import-mod')}>{t('updates.mods')} · {t('common.install')} (.zip)</button>
            <button disabled={pending} className="button secondary" onClick={() => run('pull-mods')}>{t('updates.mods')} · {t('common.reload')}</button>
            <button disabled={pending} className="button secondary" onClick={() => run('plan-mods')}>{t('updates.mods')} · {t('updates.check')}</button>
          </div>}
          <label>Server ZIP · SHA-256<input disabled={pending} value={sha256} onChange={e => setSha256(e.target.value)} /></label>
        </>}
        {preview && <>
          <p>{server.name} · ShroudForge {preview.plan.version} · {preview.plan.build}</p>
          <details open><summary>{preview.plan.changes.length} · {(preview.plan.bytes / 1048576).toFixed(2)} MiB</summary>
            {preview.plan.changes.map(path => <p key={path}>
              {preview.plan.removed.includes(path) ? '? ' : preview.plan.added.includes(path) ? '+ ' : '~ '}
              {path}
            </p>)}</details>
          {preview.items.map((item, index) => <p key={index}>
            {item.repair ? t('updater.installation.repair') : item.title}{' '}
            {item.previousVersion && item.previousBuild != null &&
              (item.previousVersion !== preview.plan.version || String(item.previousBuild) !== preview.plan.build)
              && `${item.previousVersion} · ${item.previousBuild} → `}{item.version}
          </p>)}
          <div className="inline-actions">
            {server.panelUrl && <button className="button ghost" disabled={pending} onClick={() => run('panel')}>{t('connection.panel')}</button>}
            <label><input type="checkbox" checked={stopped} disabled={pending}
              onChange={e => setStopped(e.target.checked)} /> {t('connection.stopped')}</label>
          </div>
        </>}
        {error && <p role="alert">{error}</p>}
      </div>
      <footer>
        <button className="button ghost" disabled={pending} onClick={() => preview ? setPreview(undefined) : close()}>{t('common.cancel')}</button>
        {pending ? <span className="spinner" /> : preview ?
          <button className="button" disabled={!stopped} onClick={() => run('upload')}>
            {t(preview.items.some(item => item.repair) ? 'updater.installation.repair' : 'common.install')}
          </button> :
          operation ? <button className="button" onClick={() => run(operation)}>
            {t(operation === 'check-release' ? 'updates.check' : 'connection.preview')}
          </button> : status && !status.recoveryRequired && <button className="button" disabled={!/^[a-f0-9]{64}$/i.test(sha256.trim())}
            onClick={() => run('plan')}>{t('connection.plan')}</button>}
      </footer>
    </section>
  </div>
}
