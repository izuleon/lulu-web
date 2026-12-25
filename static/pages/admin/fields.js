// Form-field builders for the editors. Every input carries
// data-path="<dotted path into state.content>"; editor.js has one delegated
// listener that writes values back. No inline handlers.
import { html, raw, rawJoin } from '../../shared/js/dom.js';
import { state } from './state.js';

const idFor = (path) => `f-${path.replace(/[^a-zA-Z0-9]+/g, '-')}`;

function errorAttrs(path) {
  return state.fieldErrors[path] ? ' is-invalid' : '';
}

function feedback(path) {
  const msg = state.fieldErrors[path];
  return msg ? html`<div class="invalid-feedback d-block">${msg}</div>` : '';
}

/** Single-line text input. */
export function input(label, path, value, { col = 'col-md-6', type = 'text', placeholder = '', help = '', rerender = '' } = {}) {
  const id = idFor(path);
  return html`<div class="${col}">
    <label class="form-label" for="${id}">${label}</label>
    <input type="${type}" class="form-control${errorAttrs(path)}" id="${id}" data-path="${path}" value="${value ?? ''}" placeholder="${placeholder}"${raw(rerender ? html` data-rerender="${rerender}"` : '')} />
    ${raw(help ? html`<div class="form-text">${help}</div>` : '')}${raw(feedback(path))}
  </div>`;
}

/** Multi-line text. `lines: true` edits an array of strings, one per line. */
export function textarea(label, path, value, { col = 'col-12', rows = 2, lines = false, help = '' } = {}) {
  const id = idFor(path);
  const text = lines ? (value || []).join('\n') : value ?? '';
  return html`<div class="${col}">
    <label class="form-label" for="${id}">${label}</label>
    <textarea class="form-control${errorAttrs(path)}" id="${id}" rows="${rows}" data-path="${path}"${raw(lines ? ' data-format="lines"' : '')}>${text}</textarea>
    ${raw(help ? html`<div class="form-text">${help}</div>` : '')}${raw(feedback(path))}
  </div>`;
}

/** <select> with [{value, label}] options. */
export function select(label, path, value, options, { col = 'col-md-6' } = {}) {
  const id = idFor(path);
  const opts = options.map((o) => html`<option value="${o.value}"${raw(o.value === value ? ' selected' : '')}>${o.label}</option>`);
  return html`<div class="${col}">
    <label class="form-label" for="${id}">${label}</label>
    <select class="form-select${errorAttrs(path)}" id="${id}" data-path="${path}">${rawJoin(opts)}</select>${raw(feedback(path))}
  </div>`;
}

function formatBytes(n) {
  if (!n) return '';
  if (n > 1024 * 1024) return `${(n / 1024 / 1024).toFixed(1)} MB`;
  return `${Math.round(n / 1024)} KB`;
}

/** "1600×2000 · 5.8 MB" for a known upload. */
export function imageMeta(url) {
  const info = state.images[url];
  if (!info) return '';
  const dims = info.width ? `${info.width}×${info.height}` : '';
  return [dims, formatBytes(info.size_bytes)].filter(Boolean).join(' · ');
}

/** Thumbnail URL (480 variant when available). */
export const thumbFor = (url) => (state.images[url] && state.images[url].thumb) || url;

/** Image URL input + upload button + thumbnail. */
export function imageField(label, path, value, { col = 'col-12', placeholder = '/uploads/…' } = {}) {
  const id = idFor(path);
  const meta = imageMeta(value);
  return html`<div class="${col}">
    <label class="form-label" for="${id}">${label}</label>
    <div class="input-group">
      <input type="text" class="form-control${errorAttrs(path)}" id="${id}" data-path="${path}" data-rerender="editor-on-change" value="${value ?? ''}" placeholder="${placeholder}" />
      <label class="btn btn-ghost mb-0">Upload<input type="file" accept="image/jpeg,image/png,image/webp,image/gif" class="d-none" data-upload="${path}" /></label>
    </div>
    ${raw(feedback(path))}
    ${raw(value ? html`<img src="${thumbFor(value)}" class="thumb-preview mt-2" alt="" loading="lazy" />` : '')}
    ${raw(meta ? html`<div class="image-meta mt-1">${meta}</div>` : '')}
  </div>`;
}

/** Ordered list of image URLs (first = main) with upload / reorder / remove. */
export function imageList(label, path, urls, { help = '' } = {}) {
  const list = urls || [];
  const cards = list.map((url, i) => html`
    <div class="slide-card p-2 d-flex flex-column gap-1">
      ${raw(url ? html`<img src="${thumbFor(url)}" alt="Image ${i + 1}" loading="lazy" />` : '<div class="small text-secondary text-center py-4">Empty URL</div>')}
      <div class="main-badge">${i === 0 ? 'Main image' : `Slide ${i + 1}`}${raw(imageMeta(url) ? html` · ${imageMeta(url)}` : '')}</div>
      <input type="text" class="form-control form-control-sm${errorAttrs(`${path}.${i}`)}" data-path="${path}.${i}" value="${url}" placeholder="/uploads/…" aria-label="Image ${i + 1} URL" />
      <div class="d-flex justify-content-between gap-1">
        <button type="button" class="btn btn-sm btn-ghost px-2 py-0" data-action="move-item" data-path="${path}" data-index="${i}" data-dir="-1"${raw(i === 0 ? ' disabled' : '')} aria-label="Move left">←</button>
        <button type="button" class="btn btn-sm btn-ghost px-2 py-0" data-action="move-item" data-path="${path}" data-index="${i}" data-dir="1"${raw(i === list.length - 1 ? ' disabled' : '')} aria-label="Move right">→</button>
        <button type="button" class="btn btn-sm btn-danger-ghost px-2 py-0" data-action="remove-item" data-path="${path}" data-index="${i}" aria-label="Remove">×</button>
      </div>
    </div>`);
  return html`<div class="col-12">
    <div class="d-flex flex-wrap justify-content-between align-items-center gap-2 mb-2">
      <span class="form-label mb-0">${label} (${list.length})</span>
      <div class="d-flex gap-2">
        <label class="btn btn-sm btn-ghost rounded-pill px-3 mb-0">+ Upload<input type="file" accept="image/jpeg,image/png,image/webp,image/gif" class="d-none" multiple data-upload-append="${path}" /></label>
        <button type="button" class="btn btn-sm btn-ghost rounded-pill px-3" data-action="add-url" data-path="${path}">+ Add URL</button>
      </div>
    </div>
    ${raw(list.length ? html`<div class="d-flex flex-wrap gap-2">${rawJoin(cards)}</div>` : html`<div class="small text-secondary">${help || 'No images yet.'}</div>`)}
  </div>`;
}

/** Header row of a repeatable item card (title + move / remove buttons). */
export function itemHeader(title, path, index, count) {
  return html`<div class="d-flex justify-content-between align-items-center mb-3 gap-2">
    <span class="fw-semibold">${title}</span>
    <div class="d-flex gap-1">
      <button type="button" class="btn btn-sm btn-ghost rounded-pill px-2" data-action="move-item" data-path="${path}" data-index="${index}" data-dir="-1"${raw(index === 0 ? ' disabled' : '')} aria-label="Move up">↑</button>
      <button type="button" class="btn btn-sm btn-ghost rounded-pill px-2" data-action="move-item" data-path="${path}" data-index="${index}" data-dir="1"${raw(index === count - 1 ? ' disabled' : '')} aria-label="Move down">↓</button>
      <button type="button" class="btn btn-sm btn-danger-ghost rounded-pill px-3" data-action="remove-item" data-path="${path}" data-index="${index}">Remove</button>
    </div>
  </div>`;
}

/** "+ Add …" button for a list. `template` names a factory in editor.js. */
export function addButton(label, path, template) {
  return html`<button type="button" class="btn btn-sm btn-ghost rounded-pill px-3" data-action="add-item" data-path="${path}" data-template="${template}">${label}</button>`;
}

/** Wraps a wireframe body in the "Layout Preview" box. */
export function wireframeBox(inner) {
  return html`<div class="wireframe-wrap mb-4" aria-hidden="true"><div class="wireframe-caption">Layout Preview</div>${raw(inner)}</div>`;
}
