import { useEffect, useRef, useState } from 'react'
import { writeClipboardText } from '../../ui-resources/copy-to-clipboard'
import { useI18n, type TranslationKey } from '../../ui-resources/i18n'
import { Icon } from '../../ui-resources/show-icon'
import type {
  CatalogEnshroudedServer,
  CatalogEnshroudedServerGroup,
  CatalogServerAccessPassword,
} from './update-types'

type Props = {
  server: CatalogEnshroudedServer
  publicPasswords?: CatalogServerAccessPassword[]
  onJoin: (url: string) => void
}

const ROLE_LABELS = {
  admin: 'discover.server.role.admin',
  friend: 'discover.server.role.friend',
  guest: 'discover.server.role.guest',
  visitor: 'discover.server.role.visitor',
  custom: 'discover.server.role.custom',
} as const satisfies Record<string, TranslationKey>

const PERMISSION_LABELS = [
  ['can_kick_ban', 'discover.server.permission.kickBan'],
  ['can_access_inventories', 'discover.server.permission.inventories'],
  ['can_edit_world', 'discover.server.permission.editWorld'],
  ['can_edit_base', 'discover.server.permission.editBase'],
  ['can_extend_base', 'discover.server.permission.extendBase'],
] as const satisfies ReadonlyArray<readonly [keyof CatalogEnshroudedServerGroup, TranslationKey]>

function formatNumber(value: number, locale: string): string {
  return new Intl.NumberFormat(locale, { maximumFractionDigits: 0 }).format(value)
}

function languageLabel(value: string, locale: string): string {
  try {
    return new Intl.DisplayNames([locale], { type: 'language' }).of(value) || value
  } catch {
    return value
  }
}

function regionLabel(value: string, locale: string): string {
  const normalized = value.trim()
  if (/^[a-z]{2}$/i.test(normalized)) {
    try {
      return new Intl.DisplayNames([locale], { type: 'region' }).of(normalized.toUpperCase()) || normalized
    } catch {
      return normalized
    }
  }
  return normalized
    .replace(/[-_]+/g, ' ')
    .replace(/\b\w/g, (letter) => letter.toUpperCase())
}

function groupRole(role: string | undefined, t: (key: TranslationKey) => string): string {
  const key = role ? ROLE_LABELS[role as keyof typeof ROLE_LABELS] : undefined
  if (key) return t(key)
  return (role || 'custom').replace(/[-_]+/g, ' ').replace(/\b\w/g, (letter) => letter.toUpperCase())
}

function passwordVisibility(value: string | undefined, t: (key: TranslationKey) => string): string {
  if (value === 'none') return t('discover.server.password.none')
  if (value === 'contact_owner') return t('discover.server.password.contactOwner')
  return t('discover.server.password.required')
}

function groupIcon(role: string | undefined): string {
  if (role === 'admin') return 'shield'
  if (role === 'friend') return 'users'
  return 'user'
}

export function CatalogServerDetails({ server, publicPasswords = [], onJoin }: Props) {
  const { t, locale } = useI18n()
  const [copied, setCopied] = useState(false)
  const [copiedPasswordGroup, setCopiedPasswordGroup] = useState<string | null>(null)
  const resetCopied = useRef<ReturnType<typeof setTimeout> | null>(null)
  const resetPasswordCopied = useRef<ReturnType<typeof setTimeout> | null>(null)
  const address = server.address?.trim() || ''
  const port = typeof server.query_port === 'number' && Number.isInteger(server.query_port) && server.query_port > 0 && server.query_port <= 65535
    ? server.query_port
    : undefined
  const addressWithPort = address ? `${address}${port ? `:${port}` : ''}` : ''
  const joinUrl = address && port ? `steam://connect/${encodeURIComponent(address)}:${port}` : undefined
  const ping = server.ping?.data
  const online = Boolean(ping)
  const playersOnline = ping?.players_online
  const playersMaximum = ping?.players_max
  const latency = ping?.latency
  const latencyMs = latency && typeof latency.secs === 'number' && typeof latency.nanos === 'number'
    ? Math.max(0, Math.round(latency.secs * 1000 + latency.nanos / 1_000_000))
    : undefined
  const groups = Array.isArray(server.user_groups) ? server.user_groups : []
  const languages = Array.isArray(server.languages) ? server.languages.filter(Boolean) : []
  const passwordsByGroup = new Map(
    publicPasswords
      .filter((entry) => entry.group_name.trim() && entry.password)
      .map((entry) => [entry.group_name.trim().toLowerCase(), entry.password]),
  )

  useEffect(() => () => {
    if (resetCopied.current) clearTimeout(resetCopied.current)
    if (resetPasswordCopied.current) clearTimeout(resetPasswordCopied.current)
  }, [])

  const copyAddress = async () => {
    if (!addressWithPort) return
    try {
      await writeClipboardText(addressWithPort)
      setCopied(true)
      if (resetCopied.current) clearTimeout(resetCopied.current)
      resetCopied.current = setTimeout(() => setCopied(false), 1800)
    } catch {
      setCopied(false)
    }
  }

  const copyPassword = async (groupName: string, password: string) => {
    try {
      await writeClipboardText(password)
      setCopiedPasswordGroup(groupName)
      if (resetPasswordCopied.current) clearTimeout(resetPasswordCopied.current)
      resetPasswordCopied.current = setTimeout(() => setCopiedPasswordGroup(null), 1800)
    } catch {
      setCopiedPasswordGroup(null)
    }
  }

  return (
    <section className="discover-server-card" aria-label={t('discover.detail.serverDetails')}>
      <div className="discover-server-overview">
        <div className="discover-server-metrics">
          <span className={`discover-server-status${online ? ' online' : ' offline'}`}>
            <Icon name="signal" />
            {t(online ? 'discover.server.status.online' : 'discover.server.status.offline')}
          </span>
          {typeof playersOnline === 'number' && (
            <div className="discover-server-metric">
              <span><Icon name="users" />{t('discover.server.playersOnline')}</span>
              <strong>{formatNumber(playersOnline, locale)}{typeof playersMaximum === 'number' ? ` / ${formatNumber(playersMaximum, locale)}` : ''}</strong>
            </div>
          )}
          {typeof server.verified_plays_2w === 'number' && (
            <div className="discover-server-metric">
              <span><Icon name="history" />{t('discover.server.verifiedPlays')}</span>
              <strong>{formatNumber(server.verified_plays_2w, locale)}</strong>
            </div>
          )}
          {latencyMs !== undefined && (
            <div className="discover-server-metric">
              <span><Icon name="activity" />{t('discover.server.ping')}</span>
              <strong>{t('discover.server.pingValue', { value: formatNumber(latencyMs, locale) })}</strong>
            </div>
          )}
          {server.region && (
            <div className="discover-server-metric">
              <span><Icon name="globe" />{t('discover.server.region')}</span>
              <strong>{regionLabel(server.region, locale)}</strong>
            </div>
          )}
        </div>

        <div className="discover-server-connect">
          <div className="discover-server-address">
            <span>{t('discover.server.address')}</span>
            <strong title={addressWithPort || undefined}>{addressWithPort || t('discover.server.addressUnavailable')}</strong>
            <button
              className={`discover-server-copy${copied ? ' copied' : ''}`}
              type="button"
              onClick={copyAddress}
              disabled={!addressWithPort}
              aria-label={t(copied ? 'discover.server.addressCopied' : 'discover.server.copyAddress')}
              title={t(copied ? 'discover.server.addressCopied' : 'discover.server.copyAddress')}
            >
              <Icon name={copied ? 'check' : 'copy'} />
              <span>{t(copied ? 'discover.server.copied' : 'discover.server.copyAddress')}</span>
            </button>
          </div>
          <button
            className="button discover-server-play"
            type="button"
            disabled={!joinUrl}
            onClick={() => joinUrl && onJoin(joinUrl)}
          >
            <Icon name="play" />
            {t('discover.server.play')}
          </button>
        </div>
      </div>

      <div className="discover-server-info-grid">
        <section className="discover-server-info-panel" aria-label={t('discover.server.information')}>
          <h3>{t('discover.server.information')}</h3>
          <div className="discover-server-facts">
            {ping?.game_version && <div><span>{t('discover.server.gameVersion')}</span><strong>{ping.game_version}</strong></div>}
            {ping?.name && <div><span>{t('discover.server.world')}</span><strong>{ping.name}</strong></div>}
            {ping?.map && <div><span>{t('discover.server.map')}</span><strong>{ping.map}</strong></div>}
            {typeof ping?.password_protected === 'boolean' && (
              <div>
                <span>{t('discover.server.password.title')}</span>
                <strong className={ping.password_protected ? 'protected' : 'unprotected'}>
                  <Icon name={ping.password_protected ? 'lock' : 'lock-open'} />
                  {t(ping.password_protected ? 'discover.server.password.protected' : 'discover.server.password.open')}
                </strong>
              </div>
            )}
            {languages.length > 0 && (
              <div className="discover-server-language-fact">
                <span>{t('discover.server.languages')}</span>
                <div className="discover-server-tags">
                  {languages.map((language) => <span className="discover-server-tag" key={language}><Icon name="globe" />{languageLabel(language, locale)}</span>)}
                </div>
              </div>
            )}
          </div>
        </section>

        <section className="discover-server-info-panel" aria-label={t('discover.server.communication')}>
          <h3>{t('discover.server.communication')}</h3>
          <div className="discover-server-tags">
            {typeof server.text_chat_enabled === 'boolean' && (
              <span className={`discover-server-tag${server.text_chat_enabled ? ' enabled' : ''}`}>
                <Icon name="chat" />
                {t(server.text_chat_enabled ? 'discover.server.textChat.enabled' : 'discover.server.textChat.disabled')}
              </span>
            )}
            {typeof server.voice_chat_enabled === 'boolean' && (
              <span className={`discover-server-tag${server.voice_chat_enabled ? ' enabled' : ''}`}>
                <Icon name="voice" />
                {t(server.voice_chat_enabled
                  ? server.voice_chat_mode === 'global' ? 'discover.server.voiceChat.global' : 'discover.server.voiceChat.proximity'
                  : 'discover.server.voiceChat.disabled')}
              </span>
            )}
          </div>
        </section>
      </div>

      {groups.length > 0 && (
        <section className="discover-server-groups" aria-label={t('discover.server.access')}>
          <h3>{t('discover.server.access')}</h3>
          <div className="discover-server-group-list">
            {groups.map((group, index) => {
              const groupKey = group.name?.trim().toLowerCase() || ''
              const publicPassword = passwordsByGroup.get(groupKey)
              const passwordCopied = copiedPasswordGroup === groupKey
              const permissions = PERMISSION_LABELS
                .filter(([key]) => group[key] === true)
                .map(([, key]) => t(key))
              return (
                <article className="discover-server-group" key={`${group.name || 'group'}-${index}`}>
                  <div className="discover-server-group-heading">
                    <Icon name={groupIcon(group.role)} />
                    <strong>{group.name || groupRole(group.role, t)}</strong>
                    <span className="discover-server-role">{groupRole(group.role, t)}</span>
                  </div>
                  <div className="discover-server-tags">
                    {!publicPassword && (
                      <span className="discover-server-tag"><Icon name={group.password_visibility === 'none' ? 'lock-open' : 'lock'} />{passwordVisibility(group.password_visibility, t)}</span>
                    )}
                    {publicPassword && (
                      <button
                        className={`discover-server-copy-password${passwordCopied ? ' copied' : ''}`}
                        type="button"
                        onClick={() => copyPassword(groupKey, publicPassword)}
                        aria-label={t(passwordCopied ? 'discover.server.copied' : 'discover.server.copyPassword')}
                        title={t(passwordCopied ? 'discover.server.copied' : 'discover.server.copyPassword')}
                      >
                        <Icon name={passwordCopied ? 'check' : 'copy'} />
                        <span>{t(passwordCopied ? 'discover.server.copied' : 'discover.server.copyPassword')}</span>
                      </button>
                    )}
                    {typeof group.reserved_slots === 'number' && group.reserved_slots > 0 && (
                      <span className="discover-server-tag"><Icon name="users" />{t('discover.server.reservedSlots', { count: formatNumber(group.reserved_slots, locale) })}</span>
                    )}
                    {permissions.map((permission) => <span className="discover-server-tag" key={permission}>{permission}</span>)}
                    {permissions.length === 0 && <span className="discover-server-tag muted">{t('discover.server.readOnly')}</span>}
                  </div>
                </article>
              )
            })}
          </div>
        </section>
      )}
    </section>
  )
}
