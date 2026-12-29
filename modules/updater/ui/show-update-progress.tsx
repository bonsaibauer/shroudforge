import { TranslationKey, useI18n } from '../../ui-resources/i18n'
import type { Release } from './update-types'

export function UpdateProgress({ release, compact = false }: { release: Release; compact?: boolean }) {
  const { t } = useI18n()
  const totalFiles = release.totalFiles || 0
  const completedFiles = release.completedFiles || 0
  const currentFileProgress = release.currentFileTotalBytes
    ? Math.min(
        1,
        (release.currentFileBytes || 0) / release.currentFileTotalBytes,
      )
    : 0
  const fileProgress = totalFiles
    ? Math.max(
        0,
        Math.min(100, ((completedFiles + currentFileProgress) / totalFiles) * 100),
      )
    : undefined
  const total = release.totalBytes || 0
  const downloaded = release.downloadedBytes || 0
  const installPhase = ['installing', 'restoring'].includes(release.state)
  const cancellationPending = release.state === 'cancelled'
  const finished = release.state === 'installed'
  const downloadProgress = total
    ? Math.max(0, Math.min(100, (downloaded / total) * 100))
    : undefined
  const progress = finished ? 100
    : installPhase ? fileProgress
    : release.state === 'downloading' ? downloadProgress
    : ['waitingForGame', 'staged'].includes(release.state) ? 100
    : undefined
  const speed = release.state === 'downloading' && release.bytesPerSecond
    ? `${(release.bytesPerSecond / 1024 / 1024).toFixed(1)} MB/s`
    : ''
  const fileOrTransferDetails = installPhase
    ? release.currentFile || ''
    : !cancellationPending && (total || downloaded) > 0
      ? total
        ? `${(downloaded / 1024 / 1024).toFixed(1)} / ${(total / 1024 / 1024).toFixed(1)} MB`
        : `${(downloaded / 1024 / 1024).toFixed(1)} MB`
      : ''
  const progressDetails = speed || (progress !== undefined
    ? t('updater.progress', { percent: Math.floor(progress) }) : '')
  const stepKeys: Record<string, TranslationKey> = {
    queued: 'updater.step.queued',
    downloading: 'updater.step.downloading',
    verifying: 'updater.step.verifying',
    extracting: 'updater.step.extracting',
    staged: 'updater.step.staged',
    waitingForGame: 'updates.queue.afterExit',
    installing: 'updater.step.installing',
    restoring: 'updater.step.installing',
    installed: 'updater.complete',
  }
  return (
    <div className="updater-progress-card">
      {!compact && <div className="updater-progress-label">
        <strong>{t(stepKeys[release.state] || 'updater.preparing')}</strong>
        <span>{speed || (progress !== undefined && !['waitingForGame', 'staged'].includes(release.state)
          ? t('updater.progress', { percent: Math.floor(progress) }) : '')}</span>
      </div>}
      <div
        className={`updater-progress-track ${progress === undefined ? 'indeterminate' : ''}`}
        role="progressbar" aria-label={t(stepKeys[release.state] || 'updater.preparing')}
        aria-valuemin={0} aria-valuemax={100} aria-valuenow={progress}
      >
        <i
          style={progress === undefined ? undefined : { width: `${progress}%` }}
        />
      </div>
      <div className={`updater-progress-meta${compact ? ' compact' : ''}`}>
        {compact ? <>
          <span aria-hidden={!fileOrTransferDetails}>{fileOrTransferDetails || '\u00a0'}</span>
          <span aria-hidden={!progressDetails}>{progressDetails || '\u00a0'}</span>
        </> : fileOrTransferDetails && <span>{fileOrTransferDetails}</span>}
      </div>
    </div>
  )
}
