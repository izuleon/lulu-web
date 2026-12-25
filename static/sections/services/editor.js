// Admin editor for "Card Grid" (section_type = services).
import { html, raw, rawJoin } from '../../shared/js/dom.js';
import { addButton, input, itemHeader, select, textarea } from '../../pages/admin/fields.js';

export function defaults(num) {
  return { nav_label: 'Services', label: `${num} — New Section`, title: 'Our Services', layout: 'default', services: [] };
}

export const items = {
  service: (list) => ({ num: String(list.length + 1).padStart(2, '0'), title: 'New Service', description: '' }),
};

export function renderEditor(sec, idx) {
  const p = `sections.${idx}`;
  const cards = (sec.services || []).map((s, i) => html`
    <div class="card item-card p-3 mb-3">
      ${raw(itemHeader(`${s.num} — ${s.title}`, `${p}.services`, i, sec.services.length))}
      <div class="row g-3">
        ${raw(input('Number', `${p}.services.${i}.num`, s.num, { col: 'col-md-3' }))}
        ${raw(input('Title', `${p}.services.${i}.title`, s.title, { col: 'col-md-9' }))}
        ${raw(textarea('Description', `${p}.services.${i}.description`, s.description))}
      </div>
    </div>`);
  return html`
    <div class="row g-3 mb-3">
      ${raw(select('Layout', `${p}.layout`, sec.layout || 'default', [
        { value: 'default', label: 'Stacked (Default)' },
        { value: 'split', label: 'Split (Title Left, Text Right)' },
      ]))}
    </div>
    <h3 class="h6 mt-4 mb-3 text-soft">Service Cards</h3>
    ${rawJoin(cards)}
    ${raw(addButton('+ Add Service', `${p}.services`, 'service'))}`;
}
