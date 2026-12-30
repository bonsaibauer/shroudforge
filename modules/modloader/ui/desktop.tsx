import { createContext, useEffect, useRef, useState, type ReactNode } from 'react'
import { ServerConnection, type Profile, type Status, type CatalogSelection, type ServerOperation } from '../../server-management/ServerConnection'
import { useI18n } from '../../ui-resources/i18n'
import { canLeaveSaveEditor } from '../../save-editor/ui/editor/kiln/pending'
import type { PageId, Snapshot } from './ui-snapshot'
import { ClientProfiles } from './client-profiles'
import type { CommandResult } from '../../notifications/ui/notification-types'

type Entry = { id: string; root: string; server: boolean; name?: string; profile?: Profile }
const profileKey = (p: Profile) => JSON.stringify([p.profileId, p.protocol, p.host, p.port, p.user, p.directory, p.fingerprint, p.implicitTls, p.privateKey])
type Registry = { entries: Entry[]; selected: string | null; updates?: boolean }
type Invoke = <T>(name: string, args?: Record<string, unknown>) => Promise<T>
const invoke = (window as Window & { __TAURI__?: { core: { invoke: Invoke } } }).__TAURI__?.core.invoke
export const isDesktop = !!invoke

export type DesktopTargets = {
  session: number
  runtimeP2p: boolean
  openingPage?: PageId
  entries: Entry[]
  index: number
  choose: (id: string, activate?: boolean) => void | Promise<void>
  change: (server: boolean, page?: PageId) => void
  chooseRuntime: () => void
  connect: (profile?: Profile) => void
  updateServer: (operation: ServerOperation, catalog?: CatalogSelection, ids?: string[]) => void
  addLocal: () => void
  status?: Status
}

export const DesktopContext = createContext<DesktopTargets | undefined>(undefined)

export function Desktop({ children }: { children: (targets: DesktopTargets) => ReactNode }) {
  const { t } = useI18n()
  const [entries, setEntries] = useState<Entry[]>([])
  const [activeId, setActiveId] = useState('')
  const index = entries.findIndex(item => item.id === activeId)
  const [error, setError] = useState('')
  const [remote, setRemote] = useState<Profile | true | false>(false)
  const [catalog, setCatalog] = useState<CatalogSelection>()
  const [ids, setIds] = useState<string[]>()
  const [serverOperation, setServerOperation] = useState<ServerOperation>()
  const [statuses, setStatuses] = useState<Record<string, Status>>({})
  const [busy, setBusy] = useState(true)
  const generation = useRef(0)
  const [session, setSession] = useState(0)
  const [runtimeP2p, setRuntimeP2p] = useState(false)
  const [openingPage, setOpeningPage] = useState<PageId>()
  const selecting = useRef(false)
  const lastActive = useRef('')
  const last = useRef(['', ''])
  const choose = async (id: string, activate = false, p2p = false, nextPage?: PageId) => {
    if (!invoke || selecting.current || (!activate && id === lastActive.current)) return
    if (lastActive.current && (id !== lastActive.current || p2p !== runtimeP2p) && !canLeaveSaveEditor()) return
    selecting.current = true
    setBusy(true)
    try {
      const initial = await invoke<Snapshot>('select_installation', { id, p2p })
      if (initial.installationId !== id) throw new Error(t('desktop.choose'))
      const current = ++generation.current
      last.current[Number(initial.installationTarget === 'server')] = id
      let revision = 0
      let catalogSequence = 0
      const send = async (input: Record<string, unknown>) => {
        if (generation.current !== current) return
        const requestId = String(input.requestId ?? '')
        if (input.command === 'ui-ready') {
          window.__shroudforgeUpdate(initial, 1)
          return
        }
        if (input.command === 'cursor') return
        if (input.command === 'browse-path' && input.key === 'game') {
          await load(true)
          return
        }
        const refresh = input.command === 'refresh'
        const sequence = refresh ? ++revision : revision
        try {
          const result = await invoke<{ snapshot?: Snapshot; reply?: Partial<CommandResult>
            updates?: boolean
            assessment?: unknown
            remoteData?: unknown
            logs?: Parameters<NonNullable<Window['__shroudforgeLogCopyResult']>>[0]
            error?: string } | null>('host', { id, profileContext: initial.clientProfiles
              ? { id: initial.clientProfiles.active, revision: initial.clientProfiles.revision } : undefined,
              input: { ...input, catalogSequence: ++catalogSequence } })
          if (generation.current !== current || !result) return
          if (result.snapshot?.clientProfiles && (result.snapshot.clientProfiles.active !== initial.clientProfiles?.active
            || result.snapshot.clientProfiles.revision !== initial.clientProfiles?.revision)) {
            await choose(id, true, p2p)
            return
          }
          if (result.updates) window.dispatchEvent(new Event('shroudforge-open-updates'))
          if (result.assessment) window.dispatchEvent(new CustomEvent('shroudforge-hotkey-assessed', { detail: result.assessment }))
          if (result.remoteData) window.dispatchEvent(new CustomEvent('shroudforge-remote-mod-data', { detail: result.remoteData }))
          if (result.logs) window.__shroudforgeLogCopyResult?.(result.logs)
          if (result.error) throw new Error(result.error)
          if (result.snapshot?.installationId === id && sequence === revision) window.__shroudforgeUpdate(result.snapshot)
          if (result.reply) {
            if (requestId) window.__shroudforgeCommandResult({
              ...result.reply, requestId, success: true, level: 'info', message: result.reply.message || '',
            })
            if (input.command !== 'manage-saves') await send({ command: 'refresh' })
          }
        } catch (reason) {
          if (generation.current === current) window.__shroudforgeCommandResult({
            requestId, success: false, level: 'error', message: String(reason), restoreSettings: true,
          })
        }
      }
      window.__shroudforgeDesktopPost = send
      setSession(current)
      setRuntimeP2p(p2p)
      setOpeningPage(nextPage)
      setError('')
      lastActive.current = id
      setActiveId(id)
    } catch (reason) { setError(String(reason)) }
    finally { selecting.current = false; setBusy(false) }
  }
  const load = async (add?: boolean, savedId?: string) => {
    if (!invoke) return
    setBusy(true)
    try {
      const data = await invoke<Registry>('installations', { add })
      setEntries(data.entries)
      const saved = savedId ? data.entries.find(entry => entry.id === savedId) : undefined
      if (saved) await choose(saved.id)
      else if (data.selected !== null) await choose(data.selected, true)
      else if (add === undefined && data.entries.length) await choose(data.entries[0].id)
      if (add === undefined && data.updates) {
        window.setTimeout(() => window.dispatchEvent(new Event('shroudforge-open-updates')), 0)
      }
    } catch (reason) { setError(String(reason)) }
    finally {
      setBusy(false)
      if (!lastActive.current) window.__shroudforgeStartScreen?.rendered(1)
    }
  }
  useEffect(() => { void load() }, [])
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined
    const activate = () => {
      if (selecting.current) { timer = setTimeout(activate, 100); return }
      void load()
    }
    window.addEventListener('shroudforge-activate-installation', activate)
    return () => { window.removeEventListener('shroudforge-activate-installation', activate); clearTimeout(timer) }
  }, [])
  useEffect(() => {
    if (index < 0) return
    const timer = window.setInterval(() => {
      if (!document.hidden) void window.__shroudforgeDesktopPost?.({ command: 'refresh' })
    }, 5000)
    return () => window.clearInterval(timer)
  }, [index])
  const change = (server: boolean, nextPage?: PageId) => {
    if (busy) return
    if (!server && runtimeP2p) { void choose(activeId, true, false, nextPage); return }
    const previous = last.current[Number(server)]
    const id = previous || entries.find(item => item.server === server)?.id
    if (!id && server) setRemote(true)
    else if (!id) void load(true)
    else void choose(id, false, false, nextPage)
  }
  const selected = entries[index]
  const profile = selected?.profile
  useEffect(() => {
    if (!profile?.remember || !invoke) return
    const request = invoke
    let disposed = false
    let pending = false
    const check = async () => {
      if (pending) return
      pending = true
      try {
        const status = await request<Status | null>('server_files', {
          action: 'check-due', server: profile, password: '', sha256: '',
        })
        if (status && !disposed) {
          setStatuses(current => ({ ...current, [profileKey(profile)]: status }))
          void window.__shroudforgeDesktopPost?.({ command: 'refresh' })
        }
      } catch {
        // The manual connection test shows credential or transport failures.
      } finally {
        pending = false
      }
    }
    const timer = window.setInterval(() => void check(), 60_000)
    return () => { disposed = true; window.clearInterval(timer) }
  }, [profile])
  const targets: DesktopTargets = {
    session, runtimeP2p, openingPage, index, entries, change,
    choose: (id, activate) => choose(id, activate, false,
      entries.find(entry => entry.id === id)?.server ? 'server-management' : 'play'),
    chooseRuntime: () => {
      const id = selected && !selected.server ? selected.id : last.current[0] || entries.find(item => !item.server)?.id
      if (id) void choose(id, true, true)
    },
    addLocal: () => load(true),
    connect: profile => { setServerOperation(undefined); setRemote(profile ?? true) },
    updateServer: (operation, selection, queueIds) => {
      setCatalog(selection)
      setIds(queueIds)
      if (!selected?.profile) return
      setServerOperation(operation)
      setRemote(selected.profile)
    },
    status: selected?.profile ? statuses[profileKey(selected.profile)] : undefined,
  }
  return <>
    {index < 0 ? busy ? null : <main className="shell">
      <div className="overlay"><div className="modal server-admin-modal">
        <header><h2>ShroudForge</h2></header><div className="modal-body">
        <p>{t('desktop.choose')}</p>
        {entries.map(entry => <button key={entry.id} disabled={busy} className="button" onClick={() => choose(entry.id)}>{entry.root}</button>)}
        <div className="inline-actions">
          <button className="button" disabled={busy} onClick={() => load(true)}>{t('updater.root.choose')}</button>
          <button className="button" disabled={busy} onClick={() => setRemote(true)}>{t('nav.serverManagement')}</button>
          <button className="button ghost" onClick={() => window.close()}>{t('common.close')}</button>
        </div>
      </div></div></div>
    </main> : <DesktopContext.Provider value={targets}>{children(targets)}</DesktopContext.Provider>}
    {remote && invoke && <ServerConnection invoke={invoke} operation={serverOperation} catalog={catalog} ids={ids} initial={remote === true ? undefined : remote}
      onStatus={(profile, status) => setStatuses(current => ({ ...current, [profileKey(profile)]: status }))}
      saved={id => { setRemote(false); void load(false, id) }} close={() => { setRemote(false); setServerOperation(undefined) }} />}
    {error && <div className="overlay"><div className="modal"><p>{error}</p>
      <button className="button" onClick={() => setError('')}>{t('common.close')}</button>
    </div></div>}
  </>
}

export function DesktopClientProfiles({ targets, snapshot, children }: {
  targets?: DesktopTargets
  snapshot: Snapshot
  children: (profilePicker?: ReactNode) => ReactNode
}) {
  if (!invoke || !targets || targets.runtimeP2p || targets.entries[targets.index]?.server) return children()
  return <ClientProfiles targets={targets} snapshot={snapshot} invoke={invoke}>{children}</ClientProfiles>
}

export function InstallationPicker({ targets, snapshot }: { targets: DesktopTargets; snapshot: Snapshot }) {
  const { t } = useI18n()
  const { entries, index, choose } = targets
  const active = entries[index]
  const serverView = active.server || targets.runtimeP2p
  const choices = entries.filter(entry => entry.server === serverView)
  const names = choices.map(entry => entry.profile?.name ?? entry.name ?? entry.root)
  if (!serverView && invoke) return <ClientProfiles targets={targets} snapshot={snapshot} invoke={invoke} />
  return <select className="installation-picker" value={targets.runtimeP2p ? 'runtime-p2p' : active.id} aria-label={t('desktop.choose')} title={active.root}
    onChange={event => event.target.value === 'runtime-p2p' ? targets.chooseRuntime() : event.target.value === 'remote' ? targets.connect() : event.target.value === 'local' ? targets.addLocal() : choose(event.target.value)}>
    {entries.some(entry => !entry.server) && <option value="runtime-p2p">{t('serverRuntime.option')}</option>}
    {choices.map((entry, index) => <option key={entry.id} value={entry.id}>
      {names.indexOf(names[index]) === names.lastIndexOf(names[index]) ? names[index] : `${names[index]} · ${entry.root}`}
    </option>)}
    <option value="local">+ {t('updater.root.choose')}</option>
    <option value="remote">{t('nav.serverManagement')} · SFTP / FTPS / FTP</option>
  </select>
}

export async function launchGame(id: string) {
  try { await invoke?.('start_game', { id }) }
  catch (reason) {
    window.__shroudforgeCommandResult({ requestId: '', success: false, message: String(reason), level: 'error' })
  }
}
