// Admin editor for "Story & Highlights" (section_type = about).
import { html, raw, rawJoin } from '../../shared/js/dom.js';
import { addButton, input, itemHeader, select, textarea } from '../../pages/admin/fields.js';

/** New-section defaults. */
export function defaults(num) {
  return {
    nav_label: 'About',
    label: `${num} — New Section`,
    title: 'About Us',
    layout: 'default',
    paragraphs: ['Write your story here...'],
    process_label: 'What We Execute',
    process_title: 'Our Process',
    process: [],
  };
}

/** Factories for "+ Add" buttons (data-template). */
export const items = {
  process: (list) => ({ num: String(list.length + 1).padStart(2, '0'), title: 'New Step', description: '' }),
};

export function renderEditor(sec, idx) {
  const p = `sections.${idx}`;
  const steps = (sec.process || []).map((step, i) => html`
    <div class="card item-card p-3 mb-3">
      ${raw(itemHeader(`Step ${step.num || i + 1}: ${step.title}`, `${p}.process`, i, sec.process.length))}
      <div class="row g-3">
        ${raw(input('Number', `${p}.process.${i}.num`, step.num, { col: 'col-md-3' }))}
        ${raw(input('Title', `${p}.process.${i}.title`, step.title, { col: 'col-md-9' }))}
        ${raw(textarea('Description', `${p}.process.${i}.description`, step.description))}
      </div>
    </div>`);
  return html`
    <div class="row g-3 mb-3">
      ${raw(select('Layout', `${p}.layout`, sec.layout || 'default', [
        { value: 'default', label: 'Stacked (Default)' },
        { value: 'split', label: 'Split (Title Left, Text Right)' },
      ]))}
      ${raw(textarea('Paragraphs (one per line)', `${p}.paragraphs`, sec.paragraphs, { rows: 4, lines: true }))}
      ${raw(input('Process Eyebrow', `${p}.process_label`, sec.process_label))}
      ${raw(input('Process Heading', `${p}.process_title`, sec.process_title))}
    </div>
    <h3 class="h6 mt-4 mb-3 text-soft">Process Steps</h3>
    ${rawJoin(steps)}
    ${raw(addButton('+ Add Process Step', `${p}.process`, 'process'))}`;
}
