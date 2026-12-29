import windowsLogo from '../../../assets/downloads/icon-windows.svg?inline'
import linuxLogo from '../../../assets/downloads/icon-linux.svg?inline'
import macosLogo from '../../../assets/downloads/icon-macos.svg?inline'
import toolsLogo from '../../../assets/downloads/icon-tools.svg?inline'

const platforms = {
  windows: { name: 'Windows', logo: windowsLogo },
  linux: { name: 'Linux', logo: linuxLogo },
  macos: { name: 'macOS', logo: macosLogo },
}

export function UpdatePackage({ downloadUrl }: { downloadUrl?: string }) {
  const file = downloadUrl?.split('/').pop() || ''
  const desktop = file.match(/^desktop-shroudforge-\d+\.\d+\.\d+-\d+-(windows|linux|macos)-(x64|arm64|universal)\.(exe|appimage|deb|dmg)$/)
  const game = file.match(/^(client|server)-shroudforge-\d+\.\d+\.\d+-\d+\.zip$/)
  if (!desktop && !game) return null
  const platform = desktop ? platforms[desktop[1] as keyof typeof platforms] : undefined
  const architecture = desktop?.[2] === 'arm64' ? 'ARM64'
    : desktop?.[2] === 'universal' ? 'Universal' : 'x64'
  const format = desktop?.[3] === 'appimage' ? 'AppImage' : desktop?.[3].toUpperCase()
  const label = platform ? `${platform.name} ${architecture} · ${format}`
    : `${game?.[1] === 'server' ? 'Server' : 'Client'} · ZIP`
  return <span className="update-package-label">
    <img src={platform?.logo || toolsLogo} width={22} height={22} alt="" />
    {label}
  </span>
}
