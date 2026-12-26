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

// Decode in an isolated image and upload only the square PNG pixels.
export async function faviconPng(file) {
  if (!/\.(ico|png|svg|jpe?g|webp)$/i.test(file.name)) {
    throw new Error('Choose an ICO, PNG, SVG, JPEG or WebP file.');
  }
  if (file.size > 10 * 1024 * 1024) throw new Error('Choose a favicon under 10 MB.');
  try {
    const image = new Image();
    image.src = await new Promise((resolve, reject) => {
      const reader = new FileReader();
      reader.onload = () => resolve(reader.result);
      reader.onerror = reject;
      reader.readAsDataURL(file);
    });
    await image.decode();
    const canvas = document.createElement('canvas');
    const size = 256;
    canvas.width = canvas.height = size;
    const scale = size / Math.max(image.naturalWidth, image.naturalHeight);
    const width = image.naturalWidth * scale;
    const height = image.naturalHeight * scale;
    canvas.getContext('2d').drawImage(image, (size - width) / 2, (size - height) / 2, width, height);
    const png = await new Promise((resolve) => canvas.toBlob(resolve, 'image/png'));
    if (!png) throw new Error();
    return new File([png], 'favicon.png', { type: 'image/png' });
  } catch {
    throw new Error('Could not read this favicon. Choose another image.');
  }
}
