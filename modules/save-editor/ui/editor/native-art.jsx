// Native transport for the unmodified artwork files produced by Kiln's extractor.
import React, { useEffect, useState, useSyncExternalStore } from 'react';
import { requestSaveAction } from '../api/request-save-action';
import { useGameSel } from '../api/hooks';

const pending = new Map(), queue = [], listeners = new Set();
const requests = new Set();
let active = 0, generation = 0;
export function refreshArtwork() {
  queue.splice(0).forEach(task => task.resolve(null));
  requests.forEach(controller => controller.abort());
  pending.clear(); generation++; listeners.forEach(listener => listener());
}
export const useArtworkGeneration = () => useSyncExternalStore(listener => { listeners.add(listener); return () => listeners.delete(listener); }, () => generation);
function runQueue() {
  while (active < 4 && queue.length) {
    const task = queue.shift();
    if (task.gameId !== useGameSel.getState().gameId) { task.resolve(null); continue; }
    const controller = new AbortController(); requests.add(controller);
    ++active;
    requestSaveAction('editor_art_file', { name: task.name }, controller.signal).then(task.resolve, task.reject)
      .finally(() => { requests.delete(controller); --active; runQueue(); });
  }
}
function readArtwork(url) {
  const name = String(url).split('save-editor-assets/')[1]?.split('?')[0];
  if (!name || name.includes('..')) return Promise.resolve(null);
  const gameId = useGameSel.getState().gameId;
  const key = `${gameId}:${name}`;
  if (!pending.has(key)) {
    const request = new Promise((resolve, reject) => { queue.push({ name, gameId, resolve, reject }); runQueue(); });
    pending.set(key, request);
    request.catch(() => { if (pending.get(key) === request) pending.delete(key); });
  }
  return pending.get(key);
}
export async function fetchArtwork(url, max = 64 * 1024 * 1024) {
  if (!String(url).includes('save-editor-assets/')) return fetch(url);
  const file = await readArtwork(url);
  if (!file) return new Response(null, { status: 404 });
  if (file.data.length > Math.ceil(max / 3) * 4 + 4) throw new Error('Game artwork exceeds the file size limit');
  const data = Uint8Array.from(atob(file.data), char => char.charCodeAt(0));
  if (data.length > max) throw new Error('Game artwork exceeds the file size limit');
  return new Response(data, { headers: { 'content-type': file.mime, 'content-length': String(data.length) } });
}
export async function loadArtwork(url) {
  const file = await readArtwork(url);
  return file ? `data:${file.mime};base64,${file.data}` : null;
}
export function ArtImage({ src, onError, ...props }) {
  const gen = useArtworkGeneration();
  const [source, setSource] = useState(null);
  useEffect(() => {
    let live = true;
    setSource(null);
    if (String(src).includes('save-editor-assets/')) loadArtwork(src).then(uri => { if (live) setSource(uri); }, () => {});
    else setSource(src);
    return () => { live = false; };
  }, [src, gen]);
  return source ? <img {...props} src={source} onError={onError} /> : null;
}
export function SvgArt({ href, ...props }) {
  const gen = useArtworkGeneration();
  const [source, setSource] = useState(null);
  useEffect(() => { let live = true; setSource(null); loadArtwork(href).then(uri => { if (live) setSource(uri); }, () => {}); return () => { live = false; }; }, [href, gen]);
  return source ? <image {...props} href={source} /> : null;
}
