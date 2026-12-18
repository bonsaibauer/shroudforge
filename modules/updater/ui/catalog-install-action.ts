export type CatalogInstallAction = 'install' | 'update' | 'change' | 'installed' | 'unavailable'

export function catalogInstallAction({
  versionId,
  versionNumber,
  installed,
  installedVersionId,
  installedVersionNumber,
  updateVersionId,
  explicitVersion = false,
}: {
  versionId?: string | null
  versionNumber?: string | null
  installed: boolean
  installedVersionId?: string | null
  installedVersionNumber?: string | null
  updateVersionId?: string | null
  explicitVersion?: boolean
}): CatalogInstallAction {
  if (!versionId) return installed ? 'installed' : 'unavailable'
  if (!installed) return 'install'
  if (installedVersionId === versionId || (!installedVersionId && installedVersionNumber && installedVersionNumber === versionNumber)) {
    return 'installed'
  }
  if (updateVersionId === versionId) return 'update'
  return explicitVersion ? 'change' : 'installed'
}
