// Editor for the static bottom section: contact + footer.
import { html, raw } from '../../../shared/js/dom.js';
import { input, select, textarea, wireframeBox } from '../fields.js';

const wireframe = `
  <div class="wf-box mb-2 wf-narrow">Section Label</div>
  <div class="wf-box mb-2 wf-medium">Section Title &amp; Lead</div>
  <div class="wf-box mb-3 wf-narrow">CTA Button</div>
  <div class="wf-row wf-cols-4 mb-3">
    <div class="wf-box">Location</div>
    <div class="wf-box">Phone</div>
    <div class="wf-box">Email</div>
    <div class="wf-box">Instagram</div>
  </div>
  <div class="wf-box">Footer Text</div>`;

export function renderContactEditor(c) {
  const k = c.contact;
  return html`<section class="card hoopoe-card p-4">
    <h2 class="h5 mb-3">Contact &amp; Footer <span class="type-badge ms-2">Static Bottom</span></h2>
    ${raw(wireframeBox(wireframe))}
    <div class="row g-3">
      ${raw(select('Layout', 'contact.layout', k.layout || 'default', [
        { value: 'default', label: 'Stacked (Default)' },
        { value: 'split', label: 'Split (Info Left, Card Right)' },
      ]))}
      ${raw(input('Section Label', 'contact.label', k.label))}
      ${raw(input('Section Title', 'contact.title', k.title))}
      ${raw(textarea('Section Lead', 'contact.lead', k.lead))}
      ${raw(input('CTA Button Text', 'contact.cta_text', k.cta_text))}
      ${raw(input('CTA Button Link', 'contact.cta_link', k.cta_link))}
      ${raw(input('Location', 'contact.location', k.location))}
      ${raw(input('Email', 'contact.email', k.email, { type: 'email' }))}
      ${raw(input('Phone Display', 'contact.phone_display', k.phone_display))}
      ${raw(input('Phone / WhatsApp Link', 'contact.phone_link', k.phone_link))}
      ${raw(input('Instagram Handle', 'contact.instagram_handle', k.instagram_handle))}
      ${raw(input('Instagram Link', 'contact.instagram_link', k.instagram_link))}
      ${raw(input('Footer Text', 'footer', c.footer, { col: 'col-12' }))}
    </div>
  </section>`;
}
