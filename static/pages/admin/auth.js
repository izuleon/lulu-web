// Login / logout / session check.
import { apiFetch } from '../../shared/js/api.js';
import { el } from '../../shared/js/dom.js';
import { state } from './state.js';

export function showLogin(message = '') {
  el('appView').hidden = true;
  const view = el('loginView');
  view.classList.remove('d-none');
  view.classList.add('d-flex');
  el('loginError').textContent = message;
  el('loginPassword').value = '';
  el('loginPassword').focus();
}

export function hideLogin() {
  const view = el('loginView');
  view.classList.add('d-none');
  view.classList.remove('d-flex');
  el('appView').hidden = false;
}

/** True when a valid session cookie exists. */
export async function checkAuth() {
  try {
    const res = await apiFetch('/api/admin/me');
    state.username = res.data.username;
    return Boolean(res.data.authenticated);
  } catch {
    return false;
  }
}

export function initLogin(onLoggedIn) {
  el('loginForm').addEventListener('submit', async (e) => {
    e.preventDefault();
    el('loginError').textContent = '';
    try {
      const res = await apiFetch('/api/admin/login', {
        method: 'POST',
        body: { username: el('loginUsername').value.trim(), password: el('loginPassword').value },
      });
      state.username = res.data?.username ?? el('loginUsername').value.trim();
      await onLoggedIn();
    } catch (err) {
      el('loginError').textContent = err.message;
    }
  });
}

export async function logout() {
  try {
    await apiFetch('/api/admin/logout', { method: 'POST', body: {} });
  } catch {
    // Logged out locally either way.
  }
  showLogin();
}
