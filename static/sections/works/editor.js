// Admin editor for "Filterable Showcase" (section_type = works).
import { html, raw, rawJoin } from '../../shared/js/dom.js';
import { addButton, imageField, imageList, input, itemHeader, select, textarea } from '../../pages/admin/fields.js';

export function defaults(num) {
  return {
    nav_label: 'Work',
    label: `${num} — New Section`,
    title: 'Selected Works',
    layout: 'default',
    work_categories: [
      { id: 'all', label: 'All Projects' },
      { id: 'campaign', label: 'Campaign & Documentary' },
      { id: 'portrait', label: 'Personal & Executive Portrait' },
      { id: 'event', label: 'Event & Institutional' },
    ],
    works: [],
  };
}

export const items = {
  category: (list) => ({ id: `category-${list.length + 1}`, label: 'New Category' }),
  work: () => ({
    slug: '',
    category: 'portrait',
    tag: 'Portrait',
    title: 'New Project',
    summary: '',
    cover_image: '',
    images: [],
    details: '',
    approach: '',
    deliverables: '',
    year: String(new Date().getFullYear()),
    client: '',
  }),
};

/** New projects go to the top of the list. */
export const prepend = new Set(['work']);

export function renderEditor(sec, idx) {
  const p = `sections.${idx}`;
  const cats = sec.work_categories || [];
  const catOptions = cats.filter((c) => c.id !== 'all').map((c) => ({ value: c.id, label: c.label }));

  const catRows = cats.map((c, i) => html`
    <div class="row g-2 align-items-end mb-2">
      ${raw(input('Key', `${p}.work_categories.${i}.id`, c.id, { col: 'col-4', help: i === 0 ? '`all` shows every project' : '' }))}
      ${raw(input('Label', `${p}.work_categories.${i}.label`, c.label, { col: 'col-5' }))}
      <div class="col-3 d-flex gap-1 pb-1">
        <button type="button" class="btn btn-sm btn-ghost px-2" data-action="move-item" data-path="${p}.work_categories" data-index="${i}" data-dir="-1"${raw(i === 0 ? ' disabled' : '')} aria-label="Move up">↑</button>
        <button type="button" class="btn btn-sm btn-ghost px-2" data-action="move-item" data-path="${p}.work_categories" data-index="${i}" data-dir="1"${raw(i === cats.length - 1 ? ' disabled' : '')} aria-label="Move down">↓</button>
        <button type="button" class="btn btn-sm btn-danger-ghost px-2" data-action="remove-item" data-path="${p}.work_categories" data-index="${i}" aria-label="Remove">×</button>
      </div>
    </div>`);

  const works = (sec.works || []).map((w, i) => {
    const wp = `${p}.works.${i}`;
    const options = catOptions.some((o) => o.value === w.category) || !w.category
      ? catOptions
      : [...catOptions, { value: w.category, label: `${w.category} (missing)` }];
    return html`
    <div class="card item-card p-3 mb-3">
      ${raw(itemHeader(w.title || 'Untitled Project', `${p}.works`, i, sec.works.length))}
      <div class="row g-3">
        ${raw(input('Title', `${wp}.title`, w.title))}
        ${raw(select('Category', `${wp}.category`, w.category, options))}
        ${raw(input('URL slug', `${wp}.slug`, w.slug, { col: 'col-md-4', placeholder: 'generated from the title', help: w.slug ? `/work/${w.slug}` : 'Leave empty to generate' }))}
        ${raw(input('Tag', `${wp}.tag`, w.tag, { col: 'col-md-3' }))}
        ${raw(input('Client', `${wp}.client`, w.client, { col: 'col-md-3' }))}
        ${raw(input('Year', `${wp}.year`, w.year, { col: 'col-md-2' }))}
        ${raw(textarea('Card Summary', `${wp}.summary`, w.summary))}
        ${raw(textarea('Overview / Details', `${wp}.details`, w.details))}
        ${raw(textarea('Visual Approach', `${wp}.approach`, w.approach, { col: 'col-md-6' }))}
        ${raw(textarea('Deliverables', `${wp}.deliverables`, w.deliverables, { col: 'col-md-6' }))}
        ${raw(imageField('Card Cover Image', `${wp}.cover_image`, w.cover_image, { col: 'col-md-6' }))}
        ${raw(imageList('Detail Images', `${wp}.images`, w.images, { help: 'No detail images. The modal falls back to the cover image.' }))}
      </div>
    </div>`;
  });

  return html`
    <div class="row g-3 mb-3">
      ${raw(select('Layout', `${p}.layout`, sec.layout || 'default', [
        { value: 'default', label: 'Stacked (Default)' },
        { value: 'split', label: 'Split (Title Left, Text Right)' },
      ]))}
    </div>
    <h3 class="h6 mt-4 mb-2 text-soft">Filter Categories</h3>
    ${rawJoin(catRows)}
    ${raw(addButton('+ Add Category', `${p}.work_categories`, 'category'))}
    <h3 class="h6 mt-4 mb-3 text-soft">Projects</h3>
    ${raw(addButton('+ Add Project', `${p}.works`, 'work'))}
    <div class="mt-3">${rawJoin(works)}</div>`;
}
