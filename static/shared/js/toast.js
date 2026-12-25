// Bootstrap toast helper. Expects #liveToast / #toastBody in the page.
import { el } from './dom.js';

let instance = null;

/**
 * Shows a toast. type: 'ok' | 'err'. For errors pass the request id so
 * a bug report can be matched to a log line ("Error ref: c0ffee…").
 */
export function showToast(message, type = 'ok', requestId = null) {
  const toastEl = el('liveToast');
  if (!toastEl) return;
  if (!instance) instance = new window.bootstrap.Toast(toastEl, { delay: type === 'err' ? 6000 : 2800 });
  const body = el('toastBody');
  body.textContent = message;
  if (requestId) {
    const ref = document.createElement('div');
    ref.className = 'small opacity-75 mt-1';
    ref.textContent = `Error ref: ${requestId}`;
    body.appendChild(ref);
  }
  toastEl.classList.remove('toast-ok', 'toast-err');
  toastEl.classList.add(type === 'err' ? 'toast-err' : 'toast-ok');
  toastEl.setAttribute('role', type === 'err' ? 'alert' : 'status');
  instance.show();
}

/** Shows an ApiError (or any Error) as an error toast. */
export function showError(err) {
  showToast(err.message || 'Something went wrong.', 'err', err.requestId || null);
}
