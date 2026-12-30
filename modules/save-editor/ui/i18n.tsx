// Kiln text keys use the existing ShroudForge catalogs and translator.
import React from 'react'
import { currentUiLocale, translateUi, useI18n, type TranslationKey } from '../../ui-resources/i18n'

export type TFunction = (key: string, values?: Record<string, string | number>) => string
export const t: TFunction = (key, values) => translateUi(`saveEditor.${key}` as TranslationKey, values)
export const currentLocale = currentUiLocale
export const useLanguage = () => useI18n().locale
export function useT(): TFunction { useI18n(); return t }
export function rich(key: string, values: Record<string, React.ReactNode> = {}) {
  const markers = Object.fromEntries(Object.keys(values).map(name => [name, `\u0001${name}\u0001`]))
  return <>{t(key, markers).split(/\u0001([^\u0001]+)\u0001/g).map((part, index) =>
    <React.Fragment key={index}>{index % 2 ? values[part] : part}</React.Fragment>)}</>
}
