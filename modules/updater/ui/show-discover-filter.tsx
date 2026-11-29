import { Icon } from '../../ui-resources/show-icon'
import { loaderDisplayLabel, loaderIconName } from './show-loader-badge'

type DiscoverFilterBase = {
  name: string
  label: string
  options: Array<{ value: string; label: string }>
  disabled?: boolean
  className?: string
  summary?: 'label' | 'value' | 'both'
}

type SingleDiscoverFilter = DiscoverFilterBase & {
  multiple?: false
  value: string
  onChange: (value: string) => void
}

type MultipleDiscoverFilter = DiscoverFilterBase & {
  multiple: true
  value: string[]
  allValue: string
  onChange: (value: string[]) => void
}

const CATEGORY_ICON_VALUES = new Set([
  'adventure',
  'castle',
  'cursed',
  'decoration',
  'economy',
  'equipment',
  'food',
  'game-mechanics',
  'home',
  'library',
  'magic',
  'management',
  'minigame',
  'mobs',
  'optimization',
  'social',
  'sparkworks',
  'storage',
  'technology',
  'transportation',
  'utility',
  'worldgen',
])

const CATEGORY_DISPLAY_LABELS: Record<string, string> = {
  worldgen: 'World Generation',
}

export function DiscoverFilter(props: SingleDiscoverFilter | MultipleDiscoverFilter) {
  const {
    name,
    label,
    options,
    disabled = false,
    className,
    summary = 'both',
  } = props
  const optionLabel = (option?: { value: string; label: string }) => {
    if (!option) return ''
    if (!option.value) return option.label

    const titleCase = (value: string) => value
      .split(/[-_]+/)
      .map((part) => part ? `${part[0].toUpperCase()}${part.slice(1)}` : part)
      .join(' ')

    if (className === 'category') {
      const normalized = option.value.trim().toLowerCase()
      return CATEGORY_DISPLAY_LABELS[normalized] || titleCase(option.value)
    }
    if (className === 'loader') {
      return loaderIconName(option.value) ? loaderDisplayLabel(option.value) : titleCase(option.label)
    }
    if (className === 'version-channel') return titleCase(option.label)
    return option.label
  }
  const optionIcon = (value: string) => {
    const normalized = value.trim().toLowerCase()
    let iconName: string | undefined
    if (className === 'category' && CATEGORY_ICON_VALUES.has(normalized)) {
      iconName = `category-${normalized}`
    } else if (className === 'loader') {
      iconName = loaderIconName(value)
    } else if (className === 'environment' && (normalized === 'client' || normalized === 'server')) {
      iconName = normalized
    }

    return iconName ? <Icon name={iconName} /> : null
  }
  const selectedLabel = props.multiple
    ? props.value.length
      ? options.filter((option) => props.value.includes(option.value)).map(optionLabel).join(', ')
      : optionLabel(options.find((option) => option.value === props.allValue))
    : optionLabel(options.find((option) => option.value === props.value)) || props.value
  const selection = props.multiple ? (
    <div className="discover-filter-menu" role="group" aria-label={label}>
      {options.map((option) => {
        const isAll = option.value === props.allValue
        const checked = isAll ? props.value.length === 0 : props.value.includes(option.value)
        return (
          <button
            key={option.value}
            type="button"
            className={`discover-filter-option${className ? ` ${className}` : ''}`}
            data-filter-value={option.value}
            aria-pressed={checked}
            disabled={disabled}
            onClick={() => {
              if (isAll) {
                props.onChange([])
              } else if (checked) {
                props.onChange(props.value.filter((value) => value !== option.value))
              } else {
                props.onChange([...props.value, option.value])
              }
            }}
          >
            {optionIcon(option.value)}
            <span>{optionLabel(option)}</span>
            <span className="discover-filter-option-check" aria-hidden="true">✓</span>
          </button>
        )
      })}
    </div>
  ) : (
    <div className="discover-filter-menu" role="radiogroup" aria-label={label}>
      {options.map((option) => (
        <label
          key={option.value}
          className={`discover-filter-option discover-filter-radio${className ? ` ${className}` : ''}${props.value === option.value ? ' is-selected' : ''}${disabled ? ' is-disabled' : ''}`}
          data-filter-value={option.value}
        >
          <input
            type="radio"
            name={name}
            value={option.value}
            checked={props.value === option.value}
            disabled={disabled}
            onChange={() => props.onChange(option.value)}
          />
          {optionIcon(option.value)}
          <span>{optionLabel(option)}</span>
          <span className="discover-filter-option-check" aria-hidden="true">✓</span>
        </label>
      ))}
    </div>
  )

  return (
    <details
      className={`discover-option-filter${className ? ` ${className}` : ''}`}
    >
      <summary aria-disabled={disabled} aria-label={summary === 'value' ? label : undefined}>
        <span className="discover-filter-visible">
          {summary === 'both' ? (
            <><span>{label}</span><strong>{selectedLabel}</strong></>
          ) : (
            <strong>{summary === 'label' ? label : selectedLabel}</strong>
          )}
        </span>
        <span className="discover-filter-measure" aria-hidden="true">
          {options.map((option) => (
            <span key={option.value}>
              {optionIcon(option.value)}
              {optionLabel(option)}
            </span>
          ))}
        </span>
      </summary>
      {selection}
    </details>
  )
}
