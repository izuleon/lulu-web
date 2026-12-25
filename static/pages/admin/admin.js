// /admin entry point. Wires modules together; see context/pages/admin.md.
import { apiFetch, setAuthLostHandler } from '../../shared/js/api.js';
import { el } from '../../shared/js/dom.js';
import { showError } from '../../shared/js/toast.js';
import { checkAuth, hideLogin, initLogin, logout, showLogin } from './auth.js';
import { initEditor, offerLocalBackup, renderEditor, renderTabs, selectTab } from './editor.js';
import { setRestoreHandler } from './history.js';
import { initPasswordModal, openPasswordModal } from './password-modal.js';
import { onDirtyChange, state } from './state.js';
import { loadImageInfo } from './uploads.js';

async function loadDashboard() {
  try {
    const [content] = await Promise.all([apiFetch('/api/content'), loadImageInfo()]);
    state.content = content.data;
  } catch (err) {
    showError(err);
    return;
  }
  hideLogin();
  offerLocalBackup();
  selectTab(state.activeTab);
}

function init() {
  setAuthLostHandler((err) => {
    showLogin(err.code === 'SESSION_EXPIRED' ? 'Your session expired. Please sign in again; unsaved edits are kept.' : 'Please sign in.');
  });
  initLogin(async () => {
    // Keep in-memory edits if this is a re-login after the session expired.
    if (state.content && state.dirty) {
      hideLogin();
      renderTabs();
      renderEditor();
      return;
    }
    await loadDashboard();
  });
  initEditor();
  initPasswordModal();
  setRestoreHandler(() => {
    renderTabs();
    renderEditor();
  });

  // Actions on the top bar not owned by the editor.
  document.addEventListener('click', (e) => {
    const btn = e.target.closest('[data-action="logout"], [data-action="open-password"]');
    if (!btn) return;
    e.preventDefault();
    if (btn.dataset.action === 'logout') {
      if (state.dirty && !window.confirm('You have unsaved changes. Log out anyway?')) return;
      logout();
    } else {
      openPasswordModal();
    }
  });

  onDirtyChange((dirty) => {
    el('dirtyBadge').hidden = !dirty;
  });
  window.addEventListener('beforeunload', (e) => {
    if (state.dirty) {
      e.preventDefault();
      e.returnValue = '';
    }
  });
  window.addEventListener('keydown', (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's' && !el('appView').hidden) {
      e.preventDefault();
      el('appView').querySelector('[data-action="save"]').click();
    }
  });

  checkAuth().then((ok) => (ok ? loadDashboard() : showLogin()));
}

init();
