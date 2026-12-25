// Admin state: the content document being edited and UI state.
// Edits mutate `state.content` in memory; nothing is persisted until Save.

export const MAX_SECTIONS = 10;

export const state = {
  content: null,
  activeTab: 'hero', // 'hero' | 'contact' | 'sec:<index>' | 'history' | 'themes'
  dirty: false,
  images: {}, // url -> ImageView (thumb, width, height, size_bytes)
  fieldErrors: {}, // dotted path -> message (from the last failed save)
  username: null,
};

const listeners = new Set();

/** Subscribe to dirty-state changes. */
export function onDirtyChange(fn) {
  listeners.add(fn);
}

export function setDirty(value) {
  if (state.dirty === value) return;
  state.dirty = value;
  listeners.forEach((fn) => fn(value));
}

/** Reads `a.b.0.c` from an object. */
export function getPath(obj, path) {
  return path.split('.').reduce((o, k) => (o == null ? undefined : o[k]), obj);
}

/** Writes `a.b.0.c` on an object (intermediate objects must exist). */
export function setPath(obj, path, value) {
  const keys = path.split('.');
  const last = keys.pop();
  const parent = keys.reduce((o, k) => o[k], obj);
  parent[last] = value;
}

/** The tab that owns a field path (for jumping to validation errors). */
export function tabForPath(path) {
  const m = /^sections\.(\d+)/.exec(path);
  if (m) return `sec:${m[1]}`;
  if (path.startsWith('contact') || path === 'footer') return 'contact';
  return 'hero';
}
