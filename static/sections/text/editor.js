// Admin editor for "Text Block" (section_type = text).
import { html, raw } from '../../shared/js/dom.js';
import { textarea } from '../../pages/admin/fields.js';

export function defaults(num) {
  return { nav_label: 'New Section', label: `${num} — New Section`, title: 'Custom Section', paragraphs: ['Write your story here...'] };
}

export const items = {};

export function renderEditor(sec, idx) {
  return html`<div class="row g-3 mb-3">
    ${raw(textarea('Paragraphs (one per line)', `sections.${idx}.paragraphs`, sec.paragraphs, { rows: 5, lines: true }))}
  </div>`;
}
