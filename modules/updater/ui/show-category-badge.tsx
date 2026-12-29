import { Icon } from '../../ui-resources/show-icon'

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

export function uniqueCategories(values: string[] | undefined) {
  const seen = new Set<string>()
  return (values || []).flatMap((value) => {
    const category = value.trim()
    const key = category.toLowerCase()
    if (!category || key === 'eml' || key === 'shroudforge' || seen.has(key)) return []
    seen.add(key)
    return [category]
  })
}

export function categoryDisplayLabel(value: string) {
  const normalized = value.trim().toLowerCase()
  if (CATEGORY_DISPLAY_LABELS[normalized]) return CATEGORY_DISPLAY_LABELS[normalized]
  return value
    .trim()
    .split(/[-_]+/)
    .map((part) => part ? `${part[0].toUpperCase()}${part.slice(1).toLowerCase()}` : part)
    .join(' ')
}

export function categoryIconName(value: string) {
  const normalized = value.trim().toLowerCase()
  return CATEGORY_ICON_VALUES.has(normalized) ? `category-${normalized}` : 'tag'
}

export function CategoryBadge({
  value,
  onSelect,
}: {
  value: string
  onSelect?: (value: string) => void
}) {
  const iconName = categoryIconName(value)
  const contents = (
    <>
      {iconName && <Icon name={iconName} />}
      <span>{categoryDisplayLabel(value)}</span>
    </>
  )

  if (onSelect) {
    return (
      <button
        type="button"
        className="discover-badge category discover-category-filter"
        onClick={(event) => {
          event.stopPropagation()
          onSelect(value)
        }}
      >
        {contents}
      </button>
    )
  }

  return <span className="discover-badge category">{contents}</span>
}
