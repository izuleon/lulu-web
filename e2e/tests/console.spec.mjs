import { expect, test } from '@playwright/test';

// Catches CSP violations, broken module imports, missing static assets and
// runtime JS errors. Missing *uploads* are ignored: they depend on which
// images exist on this machine (uploads are not in git), not on the code.
for (const path of ['/', '/admin']) {
  test(`no console errors or missing assets on ${path}`, async ({ page }) => {
    const errors = [];
    const missing = [];
    page.on('console', (m) => {
      if (m.type() === 'error' && !m.text().startsWith('Failed to load resource')) errors.push(m.text());
    });
    page.on('pageerror', (e) => errors.push(e.message));
    page.on('response', (r) => {
      const url = new URL(r.url());
      if (r.status() >= 400 && !url.pathname.startsWith('/uploads/') && !url.pathname.startsWith('/api/admin/me')) {
        missing.push(`${r.status()} ${url.pathname}`);
      }
    });
    await page.goto(path, { waitUntil: 'networkidle' });
    expect(errors).toEqual([]);
    expect(missing).toEqual([]);
  });
}
