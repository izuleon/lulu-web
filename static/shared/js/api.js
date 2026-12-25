// apiFetch(): the one way the admin talks to the server.
//
// Every response is either { ok: true, message?, data? } or the error shape
// { ok: false, error: { code, message, fields?, request_id } } (see
// context/errors.md). apiFetch throws an ApiError for anything that is not
// ok, including network failures and non-JSON responses, so callers can
// keep unsaved edits and show a useful message.

/** Error thrown by apiFetch. */
export class ApiError extends Error {
  constructor({ code, message, fields = [], requestId = null, status = 0 }) {
    super(message);
    this.code = code;
    this.fields = fields;
    this.requestId = requestId;
    this.status = status;
  }

  /** True when the user must log in again. */
  get needsLogin() {
    return this.code === 'UNAUTHORIZED' || this.code === 'SESSION_EXPIRED';
  }
}

const NETWORK_MESSAGE = "Couldn't reach the server, your changes are not saved.";

let onAuthLost = () => {};

/** Registers what to do on UNAUTHORIZED / SESSION_EXPIRED (go to login). */
export function setAuthLostHandler(fn) {
  onAuthLost = fn;
}

/**
 * Fetches JSON. `body` objects are sent as application/json; FormData is
 * sent as multipart. Resolves to the full success envelope.
 */
export async function apiFetch(url, { method = 'GET', body, headers = {} } = {}) {
  const init = { method, headers: { Accept: 'application/json', ...headers }, credentials: 'same-origin' };
  if (body instanceof FormData) {
    init.body = body;
  } else if (body !== undefined) {
    init.body = JSON.stringify(body);
    init.headers['Content-Type'] = 'application/json';
  }

  let res;
  try {
    res = await fetch(url, init);
  } catch {
    throw new ApiError({ code: 'NETWORK_ERROR', message: NETWORK_MESSAGE });
  }

  let data;
  try {
    data = await res.json();
  } catch {
    throw new ApiError({
      code: 'BAD_RESPONSE',
      message: res.ok ? 'The server sent an unexpected response.' : NETWORK_MESSAGE,
      requestId: res.headers.get('X-Request-Id'),
      status: res.status,
    });
  }

  if (res.ok && data && data.ok) return data;

  const err = (data && data.error) || {};
  const apiErr = new ApiError({
    code: err.code || 'INTERNAL_ERROR',
    message: err.message || `Request failed (${res.status}).`,
    fields: err.fields || [],
    requestId: err.request_id || res.headers.get('X-Request-Id'),
    status: res.status,
  });
  if (apiErr.needsLogin) onAuthLost(apiErr);
  throw apiErr;
}
