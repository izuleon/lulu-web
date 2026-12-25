// History tab: list saved revisions, preview one, restore one.
import { apiFetch } from '../../shared/js/api.js';
import { html, raw } from '../../shared/js/dom.js';
import { showError, showToast } from '../../shared/js/toast.js';
import { setDirty, state } from './state.js';

let onRestored = () => {};

/** Called after a restore so the editor can re-render with new content. */
export function setRestoreHandler(fn) {
  onRestored = fn;
}

function row(r, isLatest) {
  const when = new Date(r.saved_at).toLocaleString();
  return html`<tr>
    <td class="text-nowrap">#${r.id}${raw(isLatest ? ' <span class="badge text-bg-secondary ms-1">current</span>' : '')}</td>
    <td class="text-nowrap">${when}</td>
    <td>${r.saved_by}</td>
    <td>${r.note || '—'}</td>
    <td class="text-nowrap small text-secondary">${r.sections} sections · ${r.works} works</td>
    <td class="text-end text-nowrap">
      <a class="btn btn-sm btn-ghost rounded-pill px-3" href="/admin/history/${r.id}/preview" target="_blank" rel="noopener">Preview ↗</a>
      ${raw(isLatest ? '' : html`<button type="button" class="btn btn-sm btn-accent rounded-pill px-3" data-history-restore="${r.id}">Restore</button>`)}
    </td>
  </tr>`;
}

export async function renderHistory(area) {
  area.innerHTML = '<section class="card hoopoe-card p-4"><p class="text-secondary mb-0">Loading history…</p></section>';
  let list;
  try {
    list = (await apiFetch('/api/admin/revisions')).data || [];
  } catch (err) {
    showError(err);
    area.innerHTML = '<section class="card hoopoe-card p-4"><p class="text-danger mb-0">Could not load history.</p></section>';
    return;
  }
  area.innerHTML = html`<section class="card hoopoe-card p-4">
    <h2 class="h5 mb-1">History</h2>
    <p class="small text-secondary mb-3">Every save is kept (newest first). Restoring creates a new save, so it can itself be undone.</p>
    ${raw(list.length
      ? html`<div class="table-responsive"><table class="table table-sm align-middle history-table">
          <thead><tr><th>#</th><th>Saved</th><th>By</th><th>Note</th><th>Size</th><th></th></tr></thead>
          <tbody>${raw(list.map((r, i) => row(r, i === 0)).join(''))}</tbody>
        </table></div>`
      : '<p class="text-secondary mb-0">No saves yet.</p>')}
  </section>`;

  area.querySelectorAll('[data-history-restore]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const id = btn.dataset.historyRestore;
      const warn = state.dirty ? ' Your unsaved edits will be discarded.' : '';
      if (!window.confirm(`Restore revision #${id}?${warn}`)) return;
      try {
        const res = await apiFetch(`/api/admin/revisions/${id}/restore`, { method: 'POST', body: {} });
        const content = (await apiFetch('/api/content')).data;
        state.content = content;
        setDirty(false);
        showToast(res.message || `Restored revision #${id}.`, res.data.missing_images.length ? 'err' : 'ok');
        onRestored();
      } catch (err) {
        showError(err);
      }
    });
  });
}
