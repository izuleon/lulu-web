// Editor for the static top section: brand + hero.
import { html, raw } from '../../../shared/js/dom.js';
import { imageField, input, textarea, wireframeBox } from '../fields.js';

const wireframe = `
  <div class="wf-row wf-cols-2 mb-2">
    <div class="wf-box text-start">Brand Name &amp; Subtitle</div>
    <div class="wf-box text-end">Nav Links</div>
  </div>
  <div class="wf-row wf-cols-2 align-items-stretch">
    <div class="d-flex flex-column gap-2">
      <div class="wf-box">Eyebrow</div>
      <div class="wf-box wf-tall">Hero Title (Line 1 / Line 2)</div>
      <div class="wf-box">Tagline &amp; Description</div>
      <div class="d-flex gap-2">
        <div class="wf-box flex-fill">Primary Button</div>
        <div class="wf-box flex-fill">Secondary Button</div>
      </div>
    </div>
    <div class="wf-box d-flex align-items-center justify-content-center">Hero Portrait<br><span class="opacity-75">4:5 Image</span></div>
  </div>`;

export function renderHeroEditor(c) {
  const previewSrc = c.brand.favicon_url || (c.brand.favicon_svg
    ? `data:image/svg+xml;charset=utf-8,${encodeURIComponent(c.brand.favicon_svg)}`
    : '/static/shared/img/favicon.svg');
  return html`<section class="card cms-card p-4">
    <h2 class="h5 mb-3">Brand &amp; Hero <span class="type-badge ms-2">Static Top</span></h2>
    ${raw(wireframeBox(wireframe))}
    <div class="row g-3">
      ${raw(input('Brand Name', 'brand.name', c.brand.name))}
      ${raw(input('Brand Subtitle', 'brand.sub', c.brand.sub))}
      <div class="col-12">
        <label class="form-label" for="faviconFile">Favicon</label>
        <div class="d-flex align-items-center gap-2 flex-wrap">
          <img id="faviconPreview" src="${previewSrc}" alt="Favicon preview" width="40" height="40" class="rounded border bg-body-tertiary" />
          <input type="file" id="faviconFile" class="form-control w-auto mw-100" data-upload="brand.favicon_url"
            accept=".ico,.png,.svg,.jpg,.jpeg,.webp" aria-describedby="faviconHelp" />
          ${raw(c.brand.favicon_url || c.brand.favicon_svg
            ? '<button type="button" class="btn btn-ghost" data-action="reset-favicon">Use default</button>' : '')}
        </div>
        <div class="form-text" id="faviconHelp">Choose an ICO, PNG, SVG, JPEG or WebP logo, then save changes. Square images work best.</div>
      </div>
      ${raw(input('Hero Eyebrow', 'hero.eyebrow', c.hero.eyebrow, { col: 'col-12' }))}
      ${raw(input('Hero Title Line 1', 'hero.title_line1', c.hero.title_line1))}
      ${raw(input('Hero Title Line 2', 'hero.title_line2', c.hero.title_line2))}
      ${raw(input('Hero Tagline', 'hero.tagline', c.hero.tagline, { col: 'col-12' }))}
      ${raw(textarea('Hero Description', 'hero.description', c.hero.description, { rows: 3 }))}
      ${raw(input('Primary Button Text', 'hero.primary_cta_text', c.hero.primary_cta_text))}
      ${raw(input('Primary Button Link', 'hero.primary_cta_link', c.hero.primary_cta_link))}
      ${raw(input('Secondary Button Text', 'hero.secondary_cta_text', c.hero.secondary_cta_text))}
      ${raw(input('Secondary Button Link', 'hero.secondary_cta_link', c.hero.secondary_cta_link))}
      ${raw(imageField('Hero Portrait Image (4:5)', 'hero.image', c.hero.image))}
    </div>
  </section>`;
}
