import { useContext, useEffect, useRef, useState, type ReactNode } from 'react'
import { DesktopContext, InstallationPicker, launchGame } from './desktop'
import { useI18n } from '../../ui-resources/i18n'
import type { TranslationKey } from '../../ui-resources/i18n'
import { Segmented } from '../../ui-resources/choose-segment'
import { Card } from '../../ui-resources/show-card'
import { FeatureBanner } from '../../ui-resources/show-feature-banner'
import { PageHeader } from '../../ui-resources/show-page-header'
import type { UpdaterCommand } from '../../updater/ui/update-types'
import type {
  ServerPermissionPlayer,
  ServerPermissionValues,
  ServerRights,
  Snapshot,
} from './ui-snapshot'
import shroudEditHammer from '../../../assets/shroudedit-hammer.png'

const SHROUDFORGE_REPOSITORY = 'https://github.com/bonsaibauer/shroudforge'

const permissionColumns: Array<{
  key: keyof ServerPermissionValues
  label: TranslationKey
}> = [
  { key: 'canKickBan', label: 'serverRights.canKickBan' },
  { key: 'canAccessInventories', label: 'serverRights.canAccessInventories' },
  { key: 'canEditWorld', label: 'serverRights.canEditWorld' },
  { key: 'canEditBase', label: 'serverRights.canEditBase' },
  { key: 'canExtendBase', label: 'serverRights.canExtendBase' },
]

type EditableServerPermissionGroup = ServerPermissionValues & {
  name: string
  syncServerLogs: boolean
}

function groupDraft(
  groups: Array<ServerPermissionValues & { name: string; syncServerLogs: boolean }>,
): EditableServerPermissionGroup[] {
  return groups.map((group) => {
    const isAdmin = permissionColumns.every(({ key }) => group[key])
    return {
      name: group.name,
      canKickBan: group.canKickBan,
      canAccessInventories: group.canAccessInventories,
      canEditWorld: group.canEditWorld,
      canEditBase: group.canEditBase,
      canExtendBase: group.canExtendBase,
      syncServerLogs: isAdmin && group.syncServerLogs,
    }
  })
}

function hasAllAdminRights(player: ServerPermissionValues) {
  return permissionColumns.every(({ key }) => player[key])
}

export function ServerManagement({
  data,
  launchControls,
  onCommand,
  serverRights,
  authenticated,
  gameRunning,
  installationDetected,
  currentVersion,
  serviceSettings,
  openUpdates,
}: {
  data: Snapshot
  launchControls: ReactNode
  onCommand: UpdaterCommand
  serverRights?: ServerRights
  authenticated: boolean
  gameRunning?: boolean
  installationDetected?: boolean
  currentVersion?: string
  serviceSettings?: Record<string, unknown>
  openUpdates: () => void
}) {
  const { t } = useI18n()
  const targets = useContext(DesktopContext)
  const selected = targets?.entries[targets.index]
  const [tab, setTab] = useState(targets && !targets.runtimeP2p ? 'server' : 'rights')
  const [draft, setDraft] = useState<EditableServerPermissionGroup[]>([])
  const [saving, setSaving] = useState(false)
  const pendingSave = useRef<string | null>(null)

  useEffect(() => {
    setDraft(serverRights ? groupDraft(serverRights.groups) : [])
    pendingSave.current = null
    setSaving(false)
  }, [serverRights])

  useEffect(() => {
    const onResult = (event: Event) => {
      const result = (event as CustomEvent<{ requestId?: string }>).detail
      if (result?.requestId && result.requestId === pendingSave.current) {
        pendingSave.current = null
        setSaving(false)
      }
    }
    window.addEventListener('shroudforge-command-result', onResult)
    return () => window.removeEventListener('shroudforge-command-result', onResult)
  }, [])

  const dirty = Boolean(
    serverRights &&
      JSON.stringify(groupDraft(serverRights.groups)) !== JSON.stringify(groupDraft(draft)),
  )

  const changeGroup = (
    groupName: string,
    key: keyof ServerPermissionValues | 'syncServerLogs',
    value: boolean,
  ) => {
    setDraft((current) =>
      current.map((group) =>
        group.name === groupName ? { ...group, [key]: value } : group,
      ),
    )
  }

  const save = () => {
    if (!dirty || saving || !authenticated) return
    const requestId = onCommand('save-server-rights', {
      values: {
        expectedGroups: groupDraft(serverRights?.groups ?? []),
        groups: groupDraft(draft),
      },
    })
    if (typeof requestId === 'string') {
      pendingSave.current = requestId
      setSaving(true)
    }
  }

  const refreshPlayers = () => {
    if (authenticated) onCommand('fetch-server-rights')
  }

  const renderPermission = (
    player: ServerPermissionValues,
    key: keyof ServerPermissionValues,
    known = true,
  ) => (
    <span
      className={`server-rights-value${known && player[key] ? ' is-enabled' : ''}`}
      aria-label={t(!known ? 'serverRights.unknown' : player[key] ? 'serverRights.allowed' : 'serverRights.denied')}
    >
      {!known ? '?' : player[key] ? '✓' : '—'}
    </span>
  )

  const renderPlayer = (player: ServerPermissionPlayer) => (
    <tr key={player.steamId}>
      <th scope="row" className="server-rights-player-name">
        <span>{player.playerName?.trim() || player.steamId}</span>
        <small>{player.steamId}</small>
      </th>
      <td>
        {player.isShroudForgeAdmin && (
          <span className="server-rights-admin">{t('serverRights.shroudforgeAdmin')}</span>
        )}
        <span>
          {player.permissionsKnown
            ? player.groupName ?? t('serverRights.noUniqueGroup')
            : t('serverRights.unknown')}
        </span>
      </td>
      {permissionColumns.map(({ key }) => (
        <td key={key}>{renderPermission(player, key, player.permissionsKnown)}</td>
      ))}
    </tr>
  )

  return (
    <>
      <PageHeader
        eyebrow={t('nav.modloader')}
        title={t('nav.serverManagement')}
        subtitle={t('serverManagement.subtitle')}
      />
      {launchControls}
      {!targets && <FeatureBanner
        variant="promo"
        brand="SHROUDEDIT"
        title={t('serverManagement.bannerTitle')}
        titleId="server-management-banner-title"
        description={t('serverManagement.description')}
        media={<img src={shroudEditHammer} alt="" />}
        badge={t('serverManagement.badge')}
      >
        <p className="feature-banner-contact">
          {t('serverManagement.invitation')}
        </p>
        <div className="feature-banner-actions">
          <button
            className="button ghost"
            type="button"
            onClick={() => onCommand('open-url', { url: SHROUDFORGE_REPOSITORY })}
          >
            {t('serverManagement.openRepository')}
          </button>
        </div>
      </FeatureBanner>}

      <Segmented
        value={tab}
        onChange={setTab}
        items={targets && !targets.runtimeP2p ? [
          ['server', t('mod.environment.server')],
          ['profiles', t('serverManagement.profiles')],
          ['connection', t('connection.title')],
          ['backups', t('connection.backups')],
        ] : [
          ['rights', t('serverRights.tab')],
          ...(targets ? [['profiles', t('serverManagement.profiles')]] as [string, string][] : []),
        ]}
      />

      {targets && tab === 'profiles' && <Card title={t('serverManagement.profiles')}>
        <InstallationPicker targets={targets} snapshot={data} />
      </Card>}
      {targets && !targets.runtimeP2p && selected && tab === 'server' && <Card title={selected.profile?.name ?? selected.name ?? 'EnshroudedServer'}>
        <p className="hint">{selected.profile ? selected.profile.protocol.toUpperCase() + ' · ' + selected.profile.host : selected.root}</p>
        {targets.status && <p>ShroudForge {targets.status.version ?? '—'} · {targets.status.build} · {targets.status.mods.length} {t('updates.mods')}</p>}
        {!selected.profile && installationDetected && <p>ShroudForge {currentVersion}</p>}
        <div className="inline-actions">
          {selected.profile ? <button className="button ghost" onClick={() => targets.connect(selected.profile)}>{t('connection.test')}</button>
            : <button className="button" disabled={gameRunning} onClick={() => launchGame(selected.id)}>
                {t(gameRunning ? 'desktop.serverRunning' : 'desktop.startServer')}
              </button>}
          {(selected.profile ? !targets.status?.recoveryRequired : !installationDetected)
            && <button className="button" onClick={() => {
              if (selected.profile) targets.updateServer('plan-install')
              else {
                onCommand('queue-latest-installation')
                openUpdates()
              }
            }}>{t(selected.profile && targets.status?.installed
              ? 'updater.installation.repair' : 'connection.installShroudForge')}</button>}
        </div>
        {selected.profile && <p className="hint">{t('connection.hostControlsServer')}</p>}
        {serviceSettings && <details>
          <summary>{t('connection.maintenance')}</summary>
          <div className="connection-fields">
            {(['serverService', 'serverWindow'] as const).map(key => {
              const value = typeof serviceSettings[key] === 'string' ? serviceSettings[key] : ''
              return <label key={selected.id + key + value}>{t(key === 'serverService' ? 'connection.serverService' : 'connection.serverWindow')}
                <input defaultValue={value} placeholder={key === 'serverWindow' ? 'HH:MM-HH:MM' : undefined}
                  onBlur={event => {
                    const next = event.target.value.trim()
                    if (next !== value) onCommand('save-setting', { scope: 'module', module: 'updates.automatic', key, value: next })
                  }} />
              </label>
            })}
          </div>
        </details>}
      </Card>}
      {targets && !targets.runtimeP2p && selected && tab === 'connection' && <Card title={t('connection.title')}>
        <div className="inline-actions">
          {selected.profile && <button className="button" onClick={() => targets.connect(selected.profile)}>{selected.profile.name}</button>}
          <button className="button" onClick={targets.addLocal}>{t('updater.root.choose')}</button>
          <button className="button" onClick={() => targets.connect()}>+ SFTP / FTPS / FTP</button>
        </div>
      </Card>}
      {targets && !targets.runtimeP2p && tab === 'backups' && <Card title={t('connection.backups')}>
        {selected?.profile ? <p className="hint">{targets.status?.backups?.join(', ') || '—'}</p>
          : <button className="button" onClick={() => onCommand('open-path', { key: 'backups' })}>{t('settings.paths.open')}</button>}
      </Card>}
      {tab === 'rights' && (
        !authenticated || !serverRights ? (
          <Card
            title={t('serverRights.tab')}
            actions={
              <button className="button ghost" type="button" disabled={!authenticated} onClick={refreshPlayers}>
                {t('serverRights.refresh')}
              </button>
            }
          >
            <p className="hint">{t('serverRights.description')}</p>
            <p className="hint">{t('serverRights.waiting')}</p>
          </Card>
        ) : (
          <>
            <Card
              title={t('serverRights.groupsTitle')}
              actions={
                <button className="button" type="button" disabled={!dirty || saving} onClick={save}>
                  {saving ? t('serverRights.saving') : t('serverRights.save')}
                </button>
              }
            >
              <p className="hint">{t('serverRights.description')}</p>
              <div className="server-rights-table-wrap">
                <table className="server-rights-table">
                  <thead>
                    <tr>
                      <th scope="col">{t('serverRights.group')}</th>
                      {permissionColumns.map(({ key, label }) => (
                        <th scope="col" key={key}>{t(label)}</th>
                      ))}
                      <th scope="col">{t('serverRights.syncServerLogs')}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {draft.map((group) => (
                      <tr key={group.name}>
                        <th scope="row">
                          <span>{group.name}</span>
                          {hasAllAdminRights(group) && (
                            <span className="server-rights-admin">
                              {t('serverRights.shroudforgeAdmin')}
                            </span>
                          )}
                        </th>
                        {permissionColumns.map(({ key, label }) => (
                          <td key={key}>
                            <input
                              aria-label={`${group.name}: ${t(label)}`}
                              type="checkbox"
                              checked={group[key]}
                              onChange={(event) => changeGroup(group.name, key, event.currentTarget.checked)}
                            />
                          </td>
                        ))}
                        <td>
                          <input
                            aria-label={`${group.name}: ${t('serverRights.syncServerLogs')}`}
                            type="checkbox"
                            checked={group.syncServerLogs}
                            disabled={!hasAllAdminRights(group)}
                            onChange={(event) => changeGroup(group.name, 'syncServerLogs', event.currentTarget.checked)}
                          />
                        </td>
                      </tr>
                    ))}
                    {draft.length === 0 && (
                      <tr><td colSpan={7}>{t('serverRights.noGroups')}</td></tr>
                    )}
                  </tbody>
                </table>
              </div>
            </Card>

            <Card
              title={t('serverRights.playersTitle')}
              actions={
                <div className="server-rights-actions">
                  <span>{serverRights.players.length}</span>
                  <button className="button ghost" type="button" onClick={refreshPlayers}>
                    {t('serverRights.refresh')}
                  </button>
                </div>
              }
            >
              <div className="server-rights-table-wrap">
                <table className="server-rights-table server-rights-player-table">
                  <thead>
                    <tr>
                      <th scope="col">{t('serverRights.player')}</th>
                      <th scope="col">{t('serverRights.group')}</th>
                      {permissionColumns.map(({ key, label }) => (
                        <th scope="col" key={key}>{t(label)}</th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {serverRights.players.map(renderPlayer)}
                    {serverRights.players.length === 0 && (
                      <tr><td colSpan={7}>{t('serverRights.noPlayers')}</td></tr>
                    )}
                  </tbody>
                </table>
              </div>
            </Card>
          </>
        )
      )}
    </>
  )
}
