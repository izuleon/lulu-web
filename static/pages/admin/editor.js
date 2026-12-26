// The content editor: tabs, per-tab forms, add/remove/move, uploads, save.
//
// Forms are plain HTML strings (fields.js); one delegated `input` listener
// writes values into state.content via data-path, and one delegated `click`
// listener handles data-action buttons. Nothing is put on `window`.
import { apiFetch } from '../../shared/js/api.js';
import { el, html, raw, rawJoin } from '../../shared/js/dom.js';
import { showError, showToast } from '../../shared/js/toast.js';
import { createPillSlider } from '../../shared/components/pill-slider.js';
import { SECTION_TYPES, itemFactory, newSection } from '../../sections/registry.js';
import { wireframeBox, input, textarea } from './fields.js';
import { MAX_SECTIONS, getPath, setDirty, setPath, state, tabForPath } from './state.js';
import { renderContactEditor } from './static-sections/contact.js';
import { renderHeroEditor } from './static-sections/hero.js';
import { faviconPng, uploadFile } from './uploads.js';
import { renderHistory } from './history.js';
import { renderThemes } from './themes.js';

const BACKUP_KEY = 'cms-unsaved-content';
let faviconPending = false;
let pills = null;
let addSectionModal = null;

// ------------------------------------------------------------------ tabs

function tabItems() {
  const secs = state.content.sections || [];
  return [
    { key: 'hero', label: 'Brand & Hero' },
    ...secs.map((s, i) => ({ key: `sec:${i}`, label: s.nav_label || s.title || `Section ${i + 1}` })),
    { key: 'contact', label: 'Contact & Footer' },
    { key: 'history', label: 'History' },
    { key: 'themes', label: 'Theme' },
  ];
}

export function renderTabs() {
  const secs = state.content.sections || [];
  el('sectionCounter').textContent = `${secs.length} / ${MAX_SECTIONS} sections`;
  el('addSectionBtn').disabled = secs.length >= MAX_SECTIONS;
  // Only the buttons container is re-rendered; the slider stays mounted.
  el('adminTabButtons').innerHTML = tabItems()
    .map((t) => html`<button type="button" class="btn btn-sm rounded-pill px-3 pill-group-item ${state.activeTab === t.key ? 'active' : ''}" role="tab" aria-selected="${state.activeTab === t.key ? 'true' : 'false'}" data-action="select-tab" data-tab="${t.key}">${t.label}</button>`)
    .join('');
  if (!pills) pills = createPillSlider(el('adminTabs'));
  requestAnimationFrame(() => pills.refresh());
}

export function selectTab(key) {
  state.activeTab = key;
  renderTabs();
  renderEditor();
}

// ---------------------------------------------------------------- editor

function sectionEditor(idx) {
  const sec = state.content.sections[idx];
  const type = SECTION_TYPES[sec.section_type];
  const p = `sections.${idx}`;
  const count = state.content.sections.length;
  const header = html`
    <div class="d-flex flex-wrap justify-content-between align-items-center gap-2 mb-3">
      <h2 class="h5 mb-0">${sec.nav_label || sec.title || 'Section'} <span class="type-badge ms-2">${type ? type.label : sec.section_type}</span></h2>
      <div class="d-flex gap-2">
        <button type="button" class="btn btn-sm btn-ghost rounded-pill px-3" data-action="move-section" data-index="${idx}" data-dir="-1"${raw(idx === 0 ? ' disabled' : '')}>← Move Left</button>
        <button type="button" class="btn btn-sm btn-ghost rounded-pill px-3" data-action="move-section" data-index="${idx}" data-dir="1"${raw(idx === count - 1 ? ' disabled' : '')}>Move Right →</button>
        <button type="button" class="btn btn-sm btn-danger-ghost rounded-pill px-3" data-action="remove-section" data-index="${idx}">Remove Section</button>
      </div>
    </div>`;
  const common = html`
    <div class="row g-3 mb-3">
      ${raw(input('Nav Label (Tab & Menu)', `${p}.nav_label`, sec.nav_label, { col: 'col-md-4', rerender: 'tabs' }))}
      ${raw(input('Section Anchor ID', `${p}.id`, sec.id, { col: 'col-md-4', help: `Link with #${sec.id}` }))}
      ${raw(input('Section Label', `${p}.label`, sec.label, { col: 'col-md-4' }))}
      ${raw(input('Section Title', `${p}.title`, sec.title, { col: 'col-12' }))}
      ${raw(textarea('Section Lead', `${p}.lead`, sec.lead))}
    </div>`;
  const body = type ? type.module.renderEditor(sec, idx) : html`<p class="text-danger">Unknown section type.</p>`;
  return html`<section class="card cms-card p-4">${raw(header)}${raw(type ? wireframeBox(type.wireframe) : '')}${raw(common)}${raw(body)}</section>`;
}

export function renderEditor() {
  const area = el('editorArea');
  const tab = state.activeTab;
  if (tab === 'hero') area.innerHTML = renderHeroEditor(state.content);
  else if (tab === 'contact') area.innerHTML = renderContactEditor(state.content);
  else if (tab === 'history') renderHistory(area);
  else if (tab === 'themes') renderThemes(area);
  else {
    const idx = Number(tab.split(':')[1]);
    if (!state.content.sections[idx]) {
      selectTab('hero');
      return;
    }
    area.innerHTML = sectionEditor(idx);
  }
}

// ------------------------------------------------------------ add section

function renderAddSectionOptions() {
  el('addSectionOptions').innerHTML = Object.entries(SECTION_TYPES)
    .map(([key, t]) => html`
      <button type="button" class="btn btn-ghost text-start p-3" data-action="add-section" data-type="${key}">
        <div class="fw-semibold">${t.label}</div>
        <div class="small text-secondary">${t.description}</div>
      </button>`)
    .join('');
}

// --------------------------------------------------------------- actions

function changed({ tabs = false } = {}) {
  setDirty(true);
  if (tabs) renderTabs();
  renderEditor();
}

function moveInArray(arr, index, dir) {
  const target = index + dir;
  if (!arr || target < 0 || target >= arr.length) return false;
  [arr[index], arr[target]] = [arr[target], arr[index]];
  return true;
}

const actions = {
  'select-tab': (d) => selectTab(d.tab),
  'open-add-section': () => addSectionModal.show(),
  'add-section': (d) => {
    if (state.content.sections.length >= MAX_SECTIONS) {
      showToast(`Maximum of ${MAX_SECTIONS} dynamic sections reached.`, 'err');
      return;
    }
    state.content.sections.push(newSection(d.type, state.content.sections.length));
    addSectionModal.hide();
    setDirty(true);
    selectTab(`sec:${state.content.sections.length - 1}`);
    showToast('Section added! Remember to click Save Changes.');
  },
  'remove-section': (d) => {
    if (!window.confirm('Remove this section?')) return;
    state.content.sections.splice(Number(d.index), 1);
    setDirty(true);
    selectTab('hero');
    showToast('Section removed. Click Save Changes to persist.');
  },
  'move-section': (d) => {
    const i = Number(d.index);
    if (moveInArray(state.content.sections, i, Number(d.dir))) {
      setDirty(true);
      selectTab(`sec:${i + Number(d.dir)}`);
    }
  },
  'add-item': (d) => {
    const list = getPath(state.content, d.path) || [];
    if (!getPath(state.content, d.path)) setPath(state.content, d.path, list);
    const factory = itemFactory(d.template);
    if (!factory) return;
    const item = factory.make(list);
    if (factory.prepend) list.unshift(item);
    else list.push(item);
    changed();
  },
  'remove-item': (d) => {
    getPath(state.content, d.path).splice(Number(d.index), 1);
    changed();
  },
  'move-item': (d) => {
    if (moveInArray(getPath(state.content, d.path), Number(d.index), Number(d.dir))) changed();
  },
  'add-url': (d) => {
    const list = getPath(state.content, d.path);
    if (list) list.push('');
    else setPath(state.content, d.path, ['']);
    changed();
  },
  'reset-favicon': () => {
    if (faviconPending) return;
    state.content.brand.favicon_url = '';
    state.content.brand.favicon_svg = '';
    changed();
  },
  save: () => save(),
};

// ------------------------------------------------------------------ save

function clearFieldErrors() {
  state.fieldErrors = {};
}

function applyFieldErrors(fields) {
  state.fieldErrors = {};
  for (const f of fields) state.fieldErrors[f.field] = f.message;
  if (fields.length) {
    const first = fields[0].field;
    selectTab(tabForPath(first));
    const input = document.querySelector(`[data-path="${CSS.escape(first)}"]`);
    input?.focus();
    input?.scrollIntoView({ block: 'center' });
  }
}

export async function save() {
  if (faviconPending) return showToast('Wait for the favicon upload to finish.', 'err');
  const note = el('saveNote').value.trim();
  const url = `/api/admin/content${note ? `?note=${encodeURIComponent(note)}` : ''}`;
  try {
    const res = await apiFetch(url, { method: 'PUT', body: state.content });
    state.content = res.data.content; // includes generated slugs
    const icon = document.querySelector('link[rel="icon"]');
    if (icon) icon.href = state.content.brand.favicon_url || '/favicon.svg?v=' + res.data.revision_id;
    clearFieldErrors();
    setDirty(false);
    localStorage.removeItem(BACKUP_KEY);
    el('saveNote').value = '';
    renderTabs();
    renderEditor();
    showToast(res.message || 'Changes saved successfully!');
  } catch (err) {
    if (err.code === 'VALIDATION_FAILED') applyFieldErrors(err.fields);
    if (err.code === 'NETWORK_ERROR' || err.code === 'BAD_RESPONSE') {
      // Keep a copy so nothing is lost even if the tab is closed.
      localStorage.setItem(BACKUP_KEY, JSON.stringify({ at: new Date().toISOString(), content: state.content }));
    }
    showError(err);
  }
}

/** Offers to restore edits saved locally after a failed save. */
export function offerLocalBackup() {
  const raw = localStorage.getItem(BACKUP_KEY);
  if (!raw) return;
  try {
    const backup = JSON.parse(raw);
    const when = new Date(backup.at).toLocaleString();
    if (window.confirm(`You have unsaved changes from ${when} that could not be saved. Restore them into the editor?`)) {
      state.content = backup.content;
      setDirty(true);
    } else {
      localStorage.removeItem(BACKUP_KEY);
    }
  } catch {
    localStorage.removeItem(BACKUP_KEY);
  }
}

// ---------------------------------------------------------------- wiring

async function handleUpload(inputEl) {
  const files = Array.from(inputEl.files || []);
  if (!files.length) return;
  const single = inputEl.dataset.upload;
  const append = inputEl.dataset.uploadAppend;
  const favicon = single === 'brand.favicon_url';
  if (favicon) {
    if (faviconPending) return;
    faviconPending = true;
    inputEl.disabled = true;
  }
  let ok = 0;
  for (const file of files) {
    try {
      const url = await uploadFile(favicon ? await faviconPng(file) : file);
      if (favicon) state.content.brand.favicon_svg = '';
      if (single) setPath(state.content, single, url);
      else {
        const list = getPath(state.content, append) || [];
        list.push(url);
        setPath(state.content, append, list);
      }
      ok += 1;
    } catch (err) {
      showError(err);
    }
  }
  if (favicon) {
    faviconPending = false;
    inputEl.disabled = false;
  }
  inputEl.value = '';
  if (ok) {
    setDirty(true);
    renderEditor();
    showToast(`Uploaded ${ok} image(s). Click "Save Changes" to persist.`);
  }
}

export function initEditor() {
  addSectionModal = new window.bootstrap.Modal(el('addSectionModal'));
  renderAddSectionOptions();

  document.addEventListener('click', (e) => {
    const btn = e.target.closest('[data-action]');
    if (!btn || btn.disabled) return;
    const fn = actions[btn.dataset.action];
    if (fn) {
      e.preventDefault();
      fn(btn.dataset);
    }
  });

  const area = el('editorArea');
  area.addEventListener('input', (e) => {
    const t = e.target;
    if (!t.dataset || !t.dataset.path) return;
    const value = t.dataset.format === 'lines'
      ? t.value.split('\n').map((s) => s.trim()).filter(Boolean)
      : t.value;
    setPath(state.content, t.dataset.path, value);
    if (state.fieldErrors[t.dataset.path]) {
      delete state.fieldErrors[t.dataset.path];
      t.classList.remove('is-invalid');
    }
    setDirty(true);
    if (t.dataset.rerender === 'tabs') renderTabs();
  });
  area.addEventListener('change', (e) => {
    const t = e.target;
    if (t.matches('input[type=file]')) handleUpload(t);
    else if (t.dataset.rerender === 'editor-on-change') renderEditor();
  });
}
