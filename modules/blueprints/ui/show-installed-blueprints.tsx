import { useEffect, useRef, useState } from 'react'
import { postRequest } from '../../transport/ui/send-host-command'
import { logUiEvent } from '../../logging/ui/log-ui-event'
import type { BlueprintInfo } from './blueprint-types'
import { useI18n } from '../../ui-resources/i18n'
import { Empty } from '../../ui-resources/show-empty-state'
import './styles.css'

function formatSize(size: number) {
  if (size < 1024 * 1024) return `${Math.max(1, Math.round(size / 1024))} KB`
  return `${(size / (1024 * 1024)).toFixed(1)} MB`
}

export function Installedblueprints({
  blueprints,
  conversionMode,
}: {
  blueprints: BlueprintInfo[]
  conversionMode: 'manual' | 'automatic'
}) {
  const { t } = useI18n()
  const coverInput = useRef<HTMLInputElement>(null)
  const [coverTarget, setCoverTarget] = useState<string | null>(null)
  const automaticRequestKey = useRef('')
  const manage = (action: string, id: string, value?: string) =>
    postRequest('manage-blueprint', { action, id, value })
  useEffect(() => {
    if (conversionMode !== 'automatic') {
      automaticRequestKey.current = ''
      return
    }
    const key = blueprints
      .filter((blueprint) => blueprint.convertible)
      .map((blueprint) => `${blueprint.name}:${blueprint.modifiedAt}`)
      .join('|')
    if (!key || key === automaticRequestKey.current) return
    automaticRequestKey.current = key
    postRequest('updater-request', {
      action: 'convert-automatic-blueprints',
      reportResult: false,
    })
  }, [conversionMode, blueprints])
  const rename = (blueprint: BlueprintInfo) => {
    const name = window.prompt(t('blueprints.namePrompt'), blueprint.name)?.trim()
    if (name) manage('rename', blueprint.name, name)
  }
  const duplicate = (blueprint: BlueprintInfo) => {
    const name = window.prompt(t('blueprints.copyNamePrompt'), `${blueprint.name}_copy`)?.trim()
    if (name) manage('duplicate', blueprint.name, name)
  }
  const chooseCover = (name: string) => {
    setCoverTarget(name)
    coverInput.current?.click()
  }
  const readCover = (file?: File) => {
    if (!file || !coverTarget) return
    if (file.size > 64 * 1024 * 1024) {
      logUiEvent({
        level: 'ERROR', source: 'modloader', operation: 'set-blueprint-cover', subject: file.name,
        message: `blueprint cover exceeds the 64 MiB limit (${file.size} bytes).`,
        notify: true, notifyMessage: t('blueprints.importTooLarge'),
      })
      setCoverTarget(null)
      return
    }
    const reader = new FileReader()
    reader.onload = () => {
      if (typeof reader.result === 'string') {
        manage('set-cover', coverTarget, reader.result)
      }
      setCoverTarget(null)
    }
    reader.onerror = () => setCoverTarget(null)
    reader.readAsDataURL(file)
  }
  return (
    <>
      <input
        ref={coverInput}
        className="blueprint-cover-input"
        type="file"
        accept="image/png,image/jpeg"
        onChange={(event) => {
          readCover(event.currentTarget.files?.[0])
          event.currentTarget.value = ''
        }}
      />
      {blueprints.length === 0 ? (
        <Empty
          title={t('blueprints.empty.title')}
          text={t('blueprints.empty.text')}
          icon="installed"
        />
      ) : (
        <div className="blueprint-grid">
          {blueprints.map((blueprint) => (
            <article className="blueprint-card" key={blueprint.name}>
              <div className="blueprint-cover">
                {blueprint.image ? (
                  <img src={blueprint.image} alt="" />
                ) : (
                  <span>
                    {blueprint.formatVersion === null
                      ? t('blueprints.versionUnknown')
                      : t('blueprints.version', { version: String(blueprint.formatVersion) })}
                  </span>
                )}
              </div>
              <div className="blueprint-card-content">
                <h3 title={blueprint.name}>{blueprint.name}</h3>
                <p className="blueprint-origin">
                  <span>{t(blueprint.source === 'shroudedit' ? 'blueprints.source.shroudedit' : 'blueprints.source.local')}</span>
                  {blueprint.projectId && <small>{blueprint.projectId}{blueprint.versionId ? ` · ${blueprint.versionId}` : ''}</small>}
                  <small>{formatSize(blueprint.size)}</small>
                </p>
                {blueprint.convertible ? (
                  <p className="blueprint-invalid" title={blueprint.validationError ?? undefined}>
                    {t('blueprints.outdated', {
                      version: String(blueprint.formatVersion ?? 7),
                    })}
                  </p>
                ) : !blueprint.valid ? (
                  <p className="blueprint-invalid" title={blueprint.validationError ?? undefined}>
                    {t('blueprints.invalid')}
                  </p>
                ) : null}
                <div className="blueprint-actions">
                  {blueprint.convertible && (
                    <button
                      className="button secondary"
                      onClick={() => postRequest('updater-request', {
                        action: 'convert-blueprint',
                        id: blueprint.name,
                      })}
                    >
                      {t('blueprints.convert')}
                    </button>
                  )}
                  <button className="button ghost" onClick={() => rename(blueprint)}>{t('blueprints.rename')}</button>
                  <button className="button ghost" onClick={() => duplicate(blueprint)}>{t('blueprints.duplicate')}</button>
                  <button className="button ghost" onClick={() => chooseCover(blueprint.name)}>{t('blueprints.cover')}</button>
                  <button
                    className="button ghost danger"
                    onClick={() => window.confirm(t('blueprints.deleteConfirm')) && manage('delete', blueprint.name)}
                  >
                    {t('blueprints.delete')}
                  </button>
                </div>
              </div>
            </article>
          ))}
        </div>
      )}
    </>
  )
}
