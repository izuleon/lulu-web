// Image uploads from the editor.
import { apiFetch } from '../../shared/js/api.js';
import { state } from './state.js';

/** Uploads one file; returns the stored URL and records its ImageView. */
export async function uploadFile(file) {
  const fd = new FormData();
  fd.append('file', file);
  const res = await apiFetch('/api/admin/upload', { method: 'POST', body: fd });
  state.images[res.data.url] = res.data.image;
  return res.data.url;
}

/** Loads thumbnail / size info for every known upload. */
export async function loadImageInfo() {
  try {
    const res = await apiFetch('/api/admin/images');
    state.images = res.data || {};
  } catch {
    state.images = {}; // thumbnails are optional; the editor still works
  }
}
