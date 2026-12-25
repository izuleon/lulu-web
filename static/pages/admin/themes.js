// Theme tab: pick the active public theme. The admin itself live-swaps to
// the chosen theme's tokens so the change is visible immediately.
import { apiFetch } from '../../shared/js/api.js';
import { html, raw } from '../../shared/js/dom.js';
import { showError, showToast } from '../../shared/js/toast.js';

/** Swaps this page's theme stylesheets without a reload. */
export function applyThemeToPage(theme) {
  document.documentElement.dataset.theme = theme.id;
  document.documentElement.dataset.bsTheme = theme.color_scheme;
  const tokens = document.querySelector('link[data-theme-tokens]');
  if (tokens) tokens.href = theme.tokens_url;
  let overrides = document.querySelector('link[data-theme-overrides]');
  if (theme.overrides_url) {
    if (!overrides) {
      overrides = document.createElement('link');
      overrides.rel = 'stylesheet';
      overrides.dataset.themeOverrides = '';
      document.head.appendChild(overrides);
    }
    overrides.href = theme.overrides_url;
  } else if (overrides) {
    overrides.remove();
  }
  document.querySelectorAll('link[data-theme-font]').forEach((l) => l.remove());
  for (const font of theme.fonts || []) {
    const l = document.createElement('link');
    l.rel = 'stylesheet';
    l.href = font;
    l.dataset.themeFont = '';
    document.head.appendChild(l);
  }
}

function card(t, active) {
  const isActive = t.id === active;
  return html`<div class="col-md-6">
    <div class="card theme-card h-100 ${isActive ? 'theme-card-active' : ''}">
      ${raw(t.preview_url ? html`<img class="card-img-top theme-preview" src="${t.preview_url}" alt="${t.name} preview" loading="lazy" />` : '')}
      <div class="card-body">
        <h3 class="h6 mb-1">${t.name} ${raw(isActive ? '<span class="badge text-bg-success ms-1">active</span>' : '')}</h3>
        <p class="small text-secondary mb-3">${t.description}</p>
        <div class="d-flex flex-wrap gap-2">
          <a class="btn btn-sm btn-ghost rounded-pill px-3" href="/?preview_theme=${t.id}" target="_blank" rel="noopener">Preview site ↗</a>
          <a class="btn btn-sm btn-ghost rounded-pill px-3" href="/admin/styleguide?theme=${t.id}" target="_blank" rel="noopener">Styleguide ↗</a>
          ${raw(isActive ? '' : html`<button type="button" class="btn btn-sm btn-accent rounded-pill px-3" data-theme-activate="${t.id}">Activate</button>`)}
        </div>
      </div>
    </div>
  </div>`;
}

export async function renderThemes(area) {
  area.innerHTML = '<section class="card hoopoe-card p-4"><p class="text-secondary mb-0">Loading themes…</p></section>';
  let data;
  try {
    data = (await apiFetch('/api/admin/themes')).data;
  } catch (err) {
    showError(err);
    area.innerHTML = '<section class="card hoopoe-card p-4"><p class="text-danger mb-0">Could not load themes.</p></section>';
    return;
  }
  area.innerHTML = html`<section class="card hoopoe-card p-4">
    <h2 class="h5 mb-1">Theme</h2>
    <p class="small text-secondary mb-3">Changes the look of the public site instantly. Content is not affected.</p>
    <div class="row g-3">${raw(data.themes.map((t) => card(t, data.active)).join(''))}</div>
  </section>`;
  area.querySelectorAll('[data-theme-activate]').forEach((btn) => {
    btn.addEventListener('click', async () => {
      try {
        const res = await apiFetch('/api/admin/theme', { method: 'PUT', body: { theme: btn.dataset.themeActivate } });
        const theme = res.data.themes.find((t) => t.id === res.data.active);
        if (theme) applyThemeToPage(theme);
        showToast(res.message || 'Theme updated.');
        renderThemes(area);
      } catch (err) {
        showError(err);
      }
    });
  });
}
