// Section registry (JS side). The Rust side is src/services/sections.rs.
//
// Adding a section type = one folder in static/sections/<type>/ (editor.js,
// wireframe.js, style.css, README.md), one entry here, plus the Rust entry,
// template partial and migration. See context/how-to-add-a-section-type.md.
import * as about from './about/editor.js';
import aboutWireframe from './about/wireframe.js';
import * as works from './works/editor.js';
import worksWireframe from './works/wireframe.js';
import * as services from './services/editor.js';
import servicesWireframe from './services/wireframe.js';
import * as text from './text/editor.js';
import textWireframe from './text/wireframe.js';

export const SECTION_TYPES = {
  about: {
    label: 'Story & Highlights',
    description: 'Editorial paragraphs with an optional row of numbered step or highlight cards.',
    module: about,
    wireframe: aboutWireframe,
  },
  works: {
    label: 'Filterable Showcase',
    description: 'Categorized card grid with animated pill filters, cover images, and detail modals.',
    module: works,
    wireframe: worksWireframe,
  },
  services: {
    label: 'Card Grid',
    description: 'Responsive multi-column grid of numbered cards with title and short copy.',
    module: services,
    wireframe: servicesWireframe,
  },
  text: {
    label: 'Text Block',
    description: 'Minimal section with an eyebrow label, heading, lead line, and body paragraphs.',
    module: text,
    wireframe: textWireframe,
  },
};

/** A complete new section of `type` (all fields present, as the API expects). */
export function newSection(type, index) {
  const num = String(index + 1).padStart(2, '0');
  const base = {
    id: `${type}-${Date.now().toString(36)}`,
    section_type: type,
    nav_label: '',
    label: '',
    title: '',
    lead: '',
    paragraphs: [],
    process_label: '',
    process_title: '',
    process: [],
    work_categories: [],
    works: [],
    services: [],
  };
  return { ...base, ...SECTION_TYPES[type].module.defaults(num) };
}

/** Finds the item factory for a data-template name across all types. */
export function itemFactory(template) {
  for (const t of Object.values(SECTION_TYPES)) {
    if (t.module.items && t.module.items[template]) {
      return { make: t.module.items[template], prepend: t.module.prepend?.has(template) ?? false };
    }
  }
  return null;
}
