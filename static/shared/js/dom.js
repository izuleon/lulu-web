// Tiny DOM helpers shared by every page. The ONLY copy — import from here.

/** document.getElementById shorthand. */
export const el = (id) => document.getElementById(id);

/** Escapes text for use inside HTML element content. */
export function escapeHtml(str) {
  return String(str ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

/** Escapes text for use inside a double-quoted HTML attribute. */
export const escapeAttr = escapeHtml;

/** Tagged template: interpolated values are HTML-escaped. */
export function html(strings, ...values) {
  return strings.reduce((out, s, i) => {
    const v = i < values.length ? values[i] : '';
    // Check for the marker, not its truthiness: raw('') must stay empty
    // instead of falling through and printing "[object Object]".
    const isRaw = v !== null && typeof v === 'object' && '__raw' in v;
    const safe = isRaw ? v.__raw : escapeHtml(v);
    return out + s + safe;
  }, '');
}

/** Marks a string as already-safe HTML for `html```. */
export const raw = (s) => ({ __raw: String(s ?? '') });

/** Joins an array of html strings into one raw value. */
export const rawJoin = (items) => raw(items.join(''));
