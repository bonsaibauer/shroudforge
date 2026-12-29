import { Icon } from '../../ui-resources/show-icon'

const loaders: Record<string, { label: string; icon: string }> = {
  eml: { label: 'EML', icon: 'loader-eml' },
  shroudforge: { label: 'ShroudForge', icon: 'loader-shroudforge' },
  shroudtopia: { label: 'Shroudtopia', icon: 'loader-shroudtopia' },
}

export function loaderIconName(value: string): string | undefined {
  return loaders[value.trim().toLowerCase()]?.icon
}

export function loaderDisplayLabel(value: string): string {
  return loaders[value.trim().toLowerCase()]?.label || value
}

export function LoaderBadge({
  value,
  pressed,
  onClick,
}: {
  value: string
  pressed?: boolean
  onClick?: () => void
}) {
  const normalized = value.trim().toLowerCase()
  const icon = loaderIconName(value)
  const content = <>{icon && <Icon name={icon} />}<span>{loaderDisplayLabel(value)}</span></>
  const className = `discover-badge loader${onClick ? ' discover-version-filter-tag' : ''}`

  return onClick ? (
    <button
      className={className}
      type="button"
      data-loader={normalized}
      data-no-row-click
      aria-pressed={pressed}
      onClick={onClick}
    >
      {content}
    </button>
  ) : (
    <span className={className} data-loader={normalized}>{content}</span>
  )
}
