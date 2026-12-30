import React, {
  createContext,
  useContext,
  useEffect,
  useMemo,
  useState,
} from 'react'
import enGB from './locales/en-GB.json'

export type Locale = string
export type LocaleSelection = Locale | 'system'
export type TranslationKey = keyof typeof enGB
export type LocaleOption = {
  locale: Locale
  code: string
  name: string
  flag: string
}
type Parameters = Record<string, string | number>
type Catalog = Record<TranslationKey, string>
type I18nValue = {
  locale: Locale
  localeSelection: LocaleSelection
  locales: LocaleOption[]
  setLocale(locale: LocaleSelection, selection?: LocaleSelection): void
  t(key: TranslationKey, parameters?: Parameters, locale?: Locale): string
}

const modules = import.meta.glob('./locales/*.json', {
  eager: true,
  import: 'default',
}) as Record<string, Catalog>
const catalogs = Object.fromEntries(
  Object.entries(modules)
    .map(([path, catalog]) => {
      const locale = path.match(/\/([^/]+)\.json$/)?.[1]
      return [locale, catalog]
    })
    .filter((entry): entry is [string, Catalog] => Boolean(entry[0])),
)
const defaultLocale = catalogs['en-GB']
  ? 'en-GB'
  : catalogs.de
    ? 'de'
    : Object.keys(catalogs)[0]
const locales = Object.entries(catalogs)
  .map(([locale, catalog]) => ({
    locale,
    code: locale.toUpperCase(),
    name: catalog['locale.name'],
    flag: catalog['locale.flag'],
  }))
  .sort((left, right) => left.name.localeCompare(right.name))
const I18nContext = createContext<I18nValue | null>(null)
let activeLocale: Locale = defaultLocale

export const currentUiLocale = () => activeLocale

export function translateUi(key: TranslationKey, parameters: Parameters = {}, locale = activeLocale): string {
  const lookup = (catalog: Record<string, string> | undefined): string | undefined => {
    if (!catalog) return undefined
    if (catalog[key] !== undefined) return catalog[key]
    const count = parameters.count
    if (typeof count !== 'number' || !Number.isFinite(count)) return undefined
    const form = new Intl.PluralRules(locale).select(count)
    return catalog[`${key}.${form}`] ?? catalog[`${key}.other`]
  }
  const template = lookup(catalogs[locale]) ?? lookup(catalogs['en-GB']) ?? String(key)
  return template.replace(/\{([A-Za-z0-9_]+)\}/g, (match, name: string) => String(parameters[name] ?? match))
}

function canonicalCatalogLocale(locale: string | null | undefined): Locale | undefined {
  if (!locale) return undefined
  const normalized = locale.replaceAll('_', '-').toLowerCase()
  if (normalized === 'en' && catalogs['en-GB']) return 'en-GB'
  return Object.keys(catalogs).find((candidate) => candidate.toLowerCase() === normalized)
}

function systemLocale(): Locale {
  const preferred = navigator.languages?.length
    ? navigator.languages
    : [navigator.language]
  for (const candidate of preferred) {
    const exact = canonicalCatalogLocale(candidate)
    if (exact) return exact
    const language = candidate.replaceAll('_', '-').split('-')[0].toLowerCase()
    const base = canonicalCatalogLocale(language)
    if (base) return base
  }
  return defaultLocale
}

function resolveLocale(selection: LocaleSelection): Locale {
  if (selection === 'system') return systemLocale()
  return canonicalCatalogLocale(selection) ?? defaultLocale
}

function normalizedSelection(selection: string | null | undefined): LocaleSelection {
  if (selection === 'system') return 'system'
  return canonicalCatalogLocale(selection) ?? 'system'
}

function storedLocaleSelection(): LocaleSelection {
  try {
    return normalizedSelection(window.localStorage.getItem('sf-language'))
  } catch {
    return 'system'
  }
}

function saveLocale(selection: LocaleSelection) {
  try {
    window.localStorage.setItem('sf-language', selection)
  } catch {
    /* Opaque WebView origins may not expose storage. */
  }
}

export function I18nProvider({ children }: { children: React.ReactNode }) {
  const [localeSelection, updateLocaleSelection] = useState<LocaleSelection>(storedLocaleSelection)
  const [locale, updateLocale] = useState<Locale>(() => resolveLocale(storedLocaleSelection()))
  activeLocale = locale
  const value = useMemo<I18nValue>(
    () => ({
      locale,
      localeSelection,
      locales,
      setLocale(next, selection = next) {
        const selected = normalizedSelection(selection)
        const resolved = resolveLocale(next)
        updateLocale(resolved)
        updateLocaleSelection(selected)
        saveLocale(selected)
      },
      t(key, parameters = {}, targetLocale = locale) {
        return translateUi(key, parameters, targetLocale)
      },
    }),
    [locale, localeSelection],
  )

  useEffect(() => {
    document.documentElement.lang = locale
  }, [locale])
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>
}

export function useI18n(): I18nValue {
  const value = useContext(I18nContext)
  if (!value) throw new Error('useI18n must be used inside I18nProvider')
  return value
}
