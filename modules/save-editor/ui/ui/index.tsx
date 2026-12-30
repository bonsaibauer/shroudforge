// Compatibility boundary: Kiln's editor views render ShroudForge controls.
import React, { useEffect, useId, useRef, useState, type ReactNode } from 'react'
import { createPortal } from 'react-dom'
import { Card as NativeCard } from '../../../ui-resources/show-card'
import { PageHeader as NativeHeader } from '../../../ui-resources/show-page-header'
import { Segmented as NativeTabs } from '../../../ui-resources/choose-segment'
import { t } from '../i18n'
import { requestSaveAction } from '../api/request-save-action'

type Props = { children?: ReactNode; [key: string]: any }
export function Button({ children, variant = '', size, icon, loading, disabled, ...props }: Props) {
  return <button type="button" {...props} className={`button k-btn ${variant.includes('danger') ? 'danger' : variant === 'ghost' ? 'ghost' : ''} ${size === 's' ? 'small' : ''} ${props.className ?? ''}`}
    disabled={disabled || loading}>{icon}{children}</button>
}
export function IconButton({ label, icon, ...props }: Props) { return <Button {...props} aria-label={label}>{icon}</Button> }
export function Card({ title, sub, actions, children, flush }: Props) {
  return <NativeCard title={title} actions={actions} flush={flush}>{sub && <p className="hint">{sub}</p>}{children}</NativeCard>
}
export function Page({ children }: Props) { return <div className="sf-save-page">{children}</div> }
export function PageHeader({ title, sub, actions, meta }: Props) {
  return <><NativeHeader title={title} subtitle={sub ?? ''} actions={actions} />
    {meta && <div className="sf-save-actions">{meta}</div>}</>
}
export function Tabs({ value, onChange, items, ...props }: Props) {
  return <div {...props}><NativeTabs value={value} onChange={onChange} items={items.map((item: any) => [item.id, <>{item.label}{item.count !== undefined ? ` (${item.count})` : ''}</>])} /></div>
}
export function Segmented({ options, ...props }: Props) { return <Tabs {...props} items={options} /> }
export function Banner({ title, children, tone = 'info', actions }: Props) {
  return <div className={`sf-save-banner ${tone}`} role={tone === 'err' ? 'alert' : 'status'}>
    {title && <strong>{title}</strong>}{children && <div>{children}</div>}{actions}</div>
}
export function Badge({ children, tone = 'neutral', ...props }: Props) { return <span {...props} className={`state-pill ${tone === 'warn' ? 'warning' : 'neutral'}`}>{children}</span> }
export function EmptyState({ title, hint, icon, framed = false }: Props) { return <div className={`sf-save-empty${framed ? ' framed' : ''}`}>{icon}<h3>{title}</h3>{hint && <p className="hint">{hint}</p>}</div> }
export function Skeleton({ lines = 2 }: Props) { return <p role="status">{t('editor.page.opening')}{' ·'.repeat(lines)}</p> }
export function Field({ label, hint, children, htmlFor }: Props) { return <label className="field" htmlFor={htmlFor}><span>{label}</span>{children}{hint && <small className="hint">{hint}</small>}</label> }
export function TextInput({ mono, ...props }: React.InputHTMLAttributes<HTMLInputElement> & { mono?: boolean }) { return <input {...props} className={mono ? 'k-mono' : ''} /> }
export function Toggle({ label, hint, checked, onChange, disabled, ...props }: Props) {
  return <label className="sf-save-toggle"><input {...props} type="checkbox" checked={checked} disabled={disabled} onChange={event => onChange(event.target.checked)} /><span>{label}{hint && <small className="hint">{hint}</small>}</span></label>
}
export function Select({ options, onChange, ...props }: Props & { onChange(value: string): void }) { return <select {...props} onChange={event => onChange(event.target.value)}>{options.map((option: any) => <option key={option.value} value={option.value}>{option.label}</option>)}</select> }
export function KeyValue({ rows }: Props) { return <dl className="sf-save-facts">{rows.filter(Boolean).map(([label, value]: any, index: number) => <React.Fragment key={index}><dt>{label}</dt><dd>{value}</dd></React.Fragment>)}</dl> }
export type Column<T> = { key: string; header: ReactNode; width?: string; align?: string; sort?: (a: T, b: T) => number; render(row: T): ReactNode }
export function Table<T>({ columns, rows, rowKey, empty, ...props }: { columns: Column<T>[]; rows: T[]; rowKey(row: T): string; empty?: ReactNode; rowHeight?: number; 'aria-label'?: string }) {
  const [sort, setSort] = useState<{ key: string; reverse: boolean }>()
  const column = columns.find(item => item.key === sort?.key)
  const sorted = column?.sort ? [...rows].sort((a, b) => column.sort!(a, b) * (sort?.reverse ? -1 : 1)) : rows
  return rows.length ? <div className="sf-save-table"><table aria-label={props['aria-label']}><thead><tr>{columns.map(col => <th key={col.key} scope="col" style={{ textAlign: col.align as any }}>{col.sort ? <button onClick={() => setSort({ key: col.key, reverse: sort?.key === col.key && !sort.reverse })}>{col.header}</button> : col.header}</th>)}</tr></thead><tbody>{sorted.map(row => <tr key={rowKey(row)}>{columns.map(col => <td key={col.key} style={{ textAlign: col.align as any }}>{col.render(row)}</td>)}</tr>)}</tbody></table></div> : empty
}
export function Menu({ label, icon, items }: Props) {
  return <details className="sf-save-menu"><summary aria-label={label}>{icon ?? '⋯'}</summary><div>{items.map((item: any, index: number) => <button key={index} className={`button ghost ${item.danger ? 'danger' : ''}`} onClick={event => { event.currentTarget.closest('details')?.removeAttribute('open'); item.onSelect() }}>{item.icon}{item.label}</button>)}</div></details>
}
export function Modal({ open, onClose, title, children, footer, width = 640, locked }: Props) {
  const ref = useRef<HTMLElement>(null)
  const titleId = useId()
  const close = useRef(onClose)
  close.current = onClose
  useEffect(() => {
    if (!open) return
    const before = document.activeElement as HTMLElement | null
    ref.current?.querySelector<HTMLElement>('[data-autofocus],button:not(:disabled),input:not(:disabled),select')?.focus()
    const key = (event: KeyboardEvent) => {
      if (event.key === 'Escape') { event.preventDefault(); event.stopImmediatePropagation(); if (!locked) close.current() }
      if (event.key !== 'Tab') return
      const items = [...(ref.current?.querySelectorAll<HTMLElement>('button:not(:disabled),input:not(:disabled),select:not(:disabled),[tabindex="0"]') ?? [])]
      const next = event.shiftKey ? items.at(-1) : items[0]
      if (document.activeElement === (event.shiftKey ? items[0] : items.at(-1))) { event.preventDefault(); next?.focus() }
    }
    window.addEventListener('keydown', key, true)
    return () => { window.removeEventListener('keydown', key, true); before?.focus() }
  }, [open, locked])
  return open ? createPortal(<div className="overlay sf-save-tools" onMouseDown={event => { if (!locked && event.target === event.currentTarget) onClose() }}>
    <section ref={ref} className="modal sf-save-modal" style={{ width }} role="dialog" aria-modal="true" aria-labelledby={titleId}>
      <header><h2 id={titleId}>{title}</h2><button className="window-control" disabled={locked} onClick={onClose} aria-label={t('common.close')}>×</button></header>
      <div className="modal-body">{children}</div>{footer && <footer>{footer}</footer>}
    </section></div>, document.body) : null
}
export function ConfirmDanger({ open, onClose, title, message, word, action, onConfirm, disabled }: Props) {
  const [typed, setTyped] = useState('')
  const [busy, setBusy] = useState(false)
  useEffect(() => { if (open) setTyped('') }, [open])
  return <Modal open={open} onClose={onClose} title={title} locked={busy} footer={<>
    <Button variant="ghost" disabled={busy} onClick={onClose}>{t('common.cancel')}</Button>
    <Button variant="danger" disabled={disabled || busy || typed.trim() !== word} onClick={async () => { setBusy(true); try { await onConfirm(); onClose() } catch {} finally { setBusy(false) } }}>{action}</Button></>}>
    <p>{message}</p><Field label={t('ui.modal.typeToConfirm', { word })}><TextInput data-autofocus value={typed} onChange={event => setTyped(event.target.value)} /></Field></Modal>
}
export const errorText = (error: unknown) => error instanceof Error ? error.message : String(error)
export const fmtBytes = (size: number) => size < 1024 ? `${size} B` : size < 1024 ** 2 ? `${(size / 1024).toFixed(1)} KiB` : `${(size / 1024 ** 2).toFixed(1)} MiB`
export const fmtTime = (date: string | number) => new Date(date).toLocaleString(document.documentElement.lang)
export const fmtAgo = fmtTime
function notify(level: 'info' | 'error', title: unknown, body?: unknown) {
  if (level === 'error' && title && typeof title === 'object' && 'hostReported' in title && title.hostReported) return
  window.__shroudforgeCommandResult?.({ requestId: '', success: level !== 'error', level, message: [errorText(title), body].filter(Boolean).join(' · ') })
}
export const toast = { ok: (title: unknown, body?: unknown, _options?: unknown) => notify('info', title, body), info: (title: unknown, body?: unknown) => notify('info', title, body), error: (error: unknown) => notify('error', error) }
export function pickPaths(options: Props = {}): Promise<string[] | null> { return requestSaveAction('pick-file', options) }
export function DropZone({ onFiles, onPaths, children, disabled, title, hint, pick }: Props & { onPaths?(paths: string[]): void }) {
  return <div className="sf-save-drop" onDragOver={event => event.preventDefault()} onDrop={event => { event.preventDefault(); if (!disabled) { const files = Array.from(event.dataTransfer.files); onFiles?.(files); onPaths?.(files.map((file: any) => file.path).filter(Boolean)) } }}>
    {title && <strong>{title}</strong>}{hint && <p className="hint">{hint}</p>}{children}
    {pick && <Button disabled={disabled} onClick={async () => { const paths = await pickPaths(pick); if (paths) onPaths?.(paths) }}>{t('editor.page.openFile')}</Button>}</div>
}
