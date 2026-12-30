import type { ModInfo } from './mod-types'
import type { Snapshot } from './ui-snapshot'
import type { BlueprintInfo } from '../../blueprints/ui/blueprint-types'
import { useRef } from 'react'
import { useI18n } from '../../ui-resources/i18n'

import { Card } from '../../ui-resources/show-card'
import { EcosystemBadge } from '../../ui-resources/show-ecosystem-badge'
import { Empty } from '../../ui-resources/show-empty-state'
import { PageHeader } from '../../ui-resources/show-page-header'
import { ModIcon } from './show-mod-icon'
import { Segmented } from '../../ui-resources/choose-segment'
import { Installedblueprints } from '../../blueprints/ui/show-installed-blueprints'
import { postRequest } from '../../transport/ui/send-host-command'
import { logUiEvent } from '../../logging/ui/log-ui-event'

export function Installed({
  mods,
  modpacks,
  removable,
  blueprints,
  blueprintConversionMode,
  blueprintsEnabled,
  select,
  tab,
  setTab,
}: {
  mods: ModInfo[]
  modpacks: Snapshot['modpacks']
  removable: boolean
  blueprints: BlueprintInfo[]
  blueprintConversionMode: 'manual' | 'automatic'
  blueprintsEnabled: boolean
  select(id: string): void
  tab: 'mods' | 'blueprints' | 'modpacks'
  setTab(tab: 'mods' | 'blueprints' | 'modpacks'): void
}) {
  const { t } = useI18n()
  const packageInput = useRef<HTMLInputElement>(null)
  const visibleTab = tab === 'blueprints' && !blueprintsEnabled ? 'mods' : tab
  const importBlueprint = (file?: File) => {
    if (!file) return
    if (file.size > 64 * 1024 * 1024) {
      logUiEvent({
        level: 'ERROR', source: 'modloader', operation: 'import-blueprint', subject: file.name,
        message: `blueprint file exceeds the 64 MiB limit (${file.size} bytes).`,
        notify: true, notifyMessage: t('blueprints.importTooLarge'),
      })
      return
    }
    const suggestedName = file.name.replace(/\.sfbp$/i, '').replace(/[^a-zA-Z0-9_-]/g, '_').slice(0, 64) || 'blueprint'
    const name = window.prompt(t('blueprints.importNamePrompt'), suggestedName)?.trim()
    if (!name) return
    const reader = new FileReader()
    reader.onload = () => {
      if (typeof reader.result === 'string') postRequest('manage-blueprint', { action: 'import', id: name, value: reader.result })
    }
    reader.onerror = () => logUiEvent({
      level: 'ERROR', source: 'modloader', operation: 'import-blueprint', subject: file.name,
      message: `Failed to read blueprint file: ${reader.error?.message || 'Unknown file read error.'}`,
      notify: true, notifyMessage: t('blueprints.importFailed'),
    })
    reader.readAsDataURL(file)
  }
  const importPackage = (file?: File) => {
    if (!file) return
    if (file.size > 64 * 1024 * 1024) {
      logUiEvent({
        level: 'ERROR', source: 'modloader', operation: 'import-package', subject: file.name,
        message: `package archive exceeds the 64 MiB limit (${file.size} bytes).`,
        notify: true, notifyMessage: t('blueprints.importTooLarge'),
      })
      return
    }
    const reader = new FileReader()
    reader.onload = () => {
      if (typeof reader.result === 'string') {
        postRequest('import-package', { action: visibleTab, value: reader.result })
      }
    }
    reader.onerror = () => logUiEvent({
      level: 'ERROR', source: 'modloader', operation: 'import-package', subject: file.name,
      message: `Failed to read package archive: ${reader.error?.message || 'Unknown file read error.'}`,
      notify: true, notifyMessage: t('blueprints.importFailed'),
    })
    reader.readAsDataURL(file)
  }
  return (
    <>
      <PageHeader
        title={t('installed.title')}
        subtitle={t('installed.subtitle')}
        actions={
          <>
            <button className="button ghost" onClick={() => packageInput.current?.click()}>{t('blueprints.import')}</button>
            <button className="button ghost" onClick={() => postRequest('open-path', { key: visibleTab === 'blueprints' ? 'blueprints' : 'mods' })}>{t('settings.paths.open')}</button>
          </>
        }
      />
      <input
        ref={packageInput}
        className="blueprint-cover-input"
        type="file"
        accept={visibleTab === 'blueprints' ? '.sfbp,application/octet-stream' : visibleTab === 'modpacks' ? '.sfpack,application/zip' : '.zip,application/zip'}
        onChange={(event) => {
          if (visibleTab === 'blueprints') importBlueprint(event.currentTarget.files?.[0])
          else importPackage(event.currentTarget.files?.[0])
          event.currentTarget.value = ''
        }}
      />
      <Segmented
        value={visibleTab}
        onChange={(value) => setTab(value as 'mods' | 'blueprints' | 'modpacks')}
        items={[
          ['mods', t('installed.tab.mods')],
          ['modpacks', t('installed.tab.modpacks')],
          ...(blueprintsEnabled
            ? ([['blueprints', t('installed.tab.blueprints')]] as [string, string][])
            : []),
        ]}
      />
      {visibleTab === 'modpacks' ? (
        <Card flush>
          {modpacks.length ? <div className="mod-list">
            {modpacks.map((pack) => <section className="mod-row" key={pack.id}>
              <span className="mod-name">
                <strong>{pack.name}</strong>
                <small>{pack.id} · {pack.mods.filter((item) => item.installed).length}/{pack.mods.filter((item) => item.selected).length} Mods</small>
                {pack.mods.map((item) => <small key={item.id}>
                  {item.id} · {item.source}{item.optional ? ` · ${t('modpack.member.optional')}` : ''}
                  {!item.selected ? ` · ${t('modpack.member.notSelected')}` : !item.installed ? ` · ${t('modpack.member.missing')}` : ''}
                </small>)}
              </span>
              <span className="mod-version">{pack.version}</span>
              {removable && <button className="button danger" onClick={() => {
                if (window.confirm(t('mod.remove.confirm', { name: pack.name })))
                  postRequest('remove-modpack', { modId: pack.id })
              }}>{t('mod.remove')}</button>}
            </section>)}
          </div> : <Empty title={t('modpack.empty')} text={t('modpack.empty')} icon="installed" />}
        </Card>
      ) : visibleTab === 'blueprints' ? (
        <Installedblueprints
          blueprints={blueprints}
          conversionMode={blueprintConversionMode}
        />
      ) : (
        <Card flush>
          {mods.length ? (
            <div className="mod-list">
              {mods.map((mod) => (
                <button
                  className="mod-row"
                  key={mod.instanceKey ?? mod.id}
                  onClick={() => select(mod.instanceKey ?? mod.id)}
                >
                  <ModIcon mod={mod} variant="list" />
                  <span className="mod-name">
                    <strong title={mod.name}>
                      {mod.name}
                      <EcosystemBadge ecosystem={mod.ecosystem} />
                    </strong>
                    <small title={mod.description || mod.id}>
                      {mod.packId ? `${mod.packId} · ` : ''}{mod.description || mod.id}
                    </small>
                  </span>
                  <span className="mod-version">{mod.version}</span>
                  <span className="chevron">›</span>
                </button>
              ))}
            </div>
          ) : (
            <Empty
              title={t('installed.empty.title')}
              text={t('installed.empty.text')}
              icon="installed"
            />
          )}
        </Card>
      )}
    </>
  )
}
