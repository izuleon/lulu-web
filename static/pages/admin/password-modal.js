// Change-password modal.
import { apiFetch } from '../../shared/js/api.js';
import { el } from '../../shared/js/dom.js';
import { showToast } from '../../shared/js/toast.js';

const MIN_LEN = 8;
let modal = null;

export function openPasswordModal() {
  el('pwForm').reset();
  el('pwError').textContent = '';
  modal.show();
}

export function initPasswordModal() {
  modal = new window.bootstrap.Modal(el('pwModal'));
  el('pwForm').addEventListener('submit', async (e) => {
    e.preventDefault();
    const current = el('currentPw').value;
    const next = el('newPw').value;
    const confirm = el('confirmPw').value;
    const errBox = el('pwError');
    errBox.textContent = '';
    if (next.length < MIN_LEN) {
      errBox.textContent = `New password must be at least ${MIN_LEN} characters.`;
      return;
    }
    if (next !== confirm) {
      errBox.textContent = 'New passwords do not match.';
      return;
    }
    try {
      await apiFetch('/api/admin/change-password', {
        method: 'POST',
        body: { current_password: current, new_password: next },
      });
      modal.hide();
      showToast('Password updated successfully.');
    } catch (err) {
      // INVALID_CREDENTIALS (wrong current password) keeps the session.
      errBox.textContent = err.fields?.[0]?.message || err.message;
    }
  });
}
