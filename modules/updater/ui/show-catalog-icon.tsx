import { useState, type ReactNode } from 'react'

export function CatalogIcon({ url, className, fallback = null }: { url?: string; className: string; fallback?: ReactNode }) {
  const [failedUrl, setFailedUrl] = useState<string>()
  if (!url || failedUrl === url) return fallback
  return <img className={className} src={url} alt="" onError={() => setFailedUrl(url)} />
}
