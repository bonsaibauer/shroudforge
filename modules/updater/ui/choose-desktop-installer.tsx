import windowsLogo from '../../../assets/downloads/icon-windows.svg?inline'
import linuxLogo from '../../../assets/downloads/icon-linux.svg?inline'
import macosLogo from '../../../assets/downloads/icon-macos.svg?inline'
import { useId } from 'react'
import { useI18n } from '../../ui-resources/i18n'
import type { DesktopInstaller } from './update-types'

const platforms = {
  windows: { name: 'Windows', logo: windowsLogo },
  linux: { name: 'Linux', logo: linuxLogo },
  macos: { name: 'macOS', logo: macosLogo },
}

const formats = {
  exe: 'EXE',
  appimage: 'AppImage',
  deb: 'DEB',
  dmg: 'DMG',
}

export function DesktopInstallerLabel({ installer }: { installer: DesktopInstaller }) {
  const platform = platforms[installer.platform]
  const architecture = installer.architecture === 'arm64' ? 'ARM64'
    : installer.architecture === 'universal' ? 'Universal' : 'x64'
  return (
    <span className="desktop-installer-label">
      <img src={platform.logo} width={22} height={22} alt="" />
      {platform.name} {architecture} · {formats[installer.format]}
    </span>
  )
}

export function DesktopInstallerOptions({
  installers, installer, downloadOnly, disabled, onChoose, onDownloadOnly,
}: {
  installers: DesktopInstaller[]
  installer: DesktopInstaller
  downloadOnly: boolean
  disabled: boolean
  onChoose(name: string): void
  onDownloadOnly(value: boolean): void
}) {
  const { t } = useI18n()
  const name = useId()
  return (
    <div className="desktop-installer-options">
      <details>
        <summary><DesktopInstallerLabel installer={installer} /></summary>
        <fieldset disabled={disabled}>
          <legend>{t('updates.desktop.choose')}</legend>
          {installers.map((option) => (
            <label key={option.name}>
              <input type="radio" name={name} checked={option.name === installer.name}
                onChange={() => onChoose(option.name)} />
              <DesktopInstallerLabel installer={option} />
              <small>{option.version}</small>
            </label>
          ))}
        </fieldset>
      </details>
      {installer.canInstall && (
        <label>
          <input type="checkbox" checked={downloadOnly} disabled={disabled}
            onChange={(event) => onDownloadOnly(event.target.checked)} />
          {t('updates.desktop.downloadOnly')}
        </label>
      )}
    </div>
  )
}
