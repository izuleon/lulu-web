import { expect, test } from '@playwright/test';
import { ADMIN_PASSWORD } from '../playwright.config.mjs';

async function login(page) {
  await page.goto('/admin');
  await page.fill('#loginUsername', 'admin');
  await page.fill('#loginPassword', ADMIN_PASSWORD);
  await page.click('#loginForm button[type=submit]');
  await expect(page.locator('#appView')).toBeVisible();
}

test('wrong password shows an error', async ({ page }) => {
  await page.goto('/admin');
  await page.fill('#loginPassword', 'definitely-wrong');
  await page.click('#loginForm button[type=submit]');
  await expect(page.locator('#loginError')).toContainText(/invalid/i);
  await expect(page.locator('#appView')).toBeHidden();
});

test('every editor tab renders cleanly with padded pill tabs', async ({ page }) => {
  await login(page);
  const tabs = page.locator('#adminTabButtons [data-tab]');
  const count = await tabs.count();
  for (let i = 0; i < count; i += 1) {
    await tabs.nth(i).click();
    await expect(tabs.nth(i)).toHaveClass(/active/);
    await page.waitForTimeout(150);
    const text = await page.locator('#editorArea').innerText();
    expect(text, `tab ${i}`).not.toContain('[object Object]');
    expect(text, `tab ${i}`).not.toContain('undefined');
  }
  const pad = await tabs.first().evaluate((b) => parseFloat(getComputedStyle(b).paddingLeft));
  expect(pad).toBeGreaterThan(4);
  // The slider sits exactly under the active tab (after its slide animation).
  await page.waitForTimeout(500);
  const slider = await page.locator('#adminTabs .pill-group-slider').boundingBox();
  const active = await page.locator('#adminTabButtons .active').boundingBox();
  expect(Math.abs(slider.x - active.x)).toBeLessThan(2);
  expect(Math.abs(slider.width - active.width)).toBeLessThan(2);
});

test('edit, save and see it on the public site', async ({ page, context }) => {
  await login(page);
  const name = `Studio ${Date.now()}`;
  await page.fill('[data-path="brand.name"]', name);
  await expect(page.locator('#dirtyBadge')).toBeVisible();
  await page.fill('#saveNote', 'e2e rename');
  await page.click('[data-action="save"]');
  await expect(page.locator('#toastBody')).toContainText(/saved/i);
  await expect(page.locator('#dirtyBadge')).toBeHidden();

  const pub = await context.newPage();
  await pub.goto('/');
  await expect(pub.locator('body')).toContainText(name);
});

test('validation errors point at the field', async ({ page }) => {
  await login(page);
  await page.fill('[data-path="hero.primary_cta_link"]', 'javascript:alert(1)');
  await page.click('[data-action="save"]');
  await expect(page.locator('[data-path="hero.primary_cta_link"]')).toHaveClass(/is-invalid/);
  await expect(page.locator('.invalid-feedback')).toBeVisible();
});

test('sections can be added from the registry modal', async ({ page }) => {
  await login(page);
  const before = await page.locator('#adminTabButtons [data-tab^="sec:"]').count();
  await page.click('#addSectionBtn');
  await page.click('#addSectionOptions [data-type="text"]');
  await expect(page.locator('#adminTabButtons [data-tab^="sec:"]')).toHaveCount(before + 1);
  await expect(page.locator('#editorArea')).toContainText('Text Block');
});

test('history lists saves and can restore', async ({ page }) => {
  await login(page);
  await page.click('[data-tab="history"]');
  await expect(page.locator('.history-table tbody tr').first()).toBeVisible();
  const restore = page.locator('[data-history-restore]').first();
  if (await restore.count()) {
    page.once('dialog', (d) => d.accept());
    await restore.click();
    await expect(page.locator('#toastBody')).toContainText(/restored/i);
  }
});

test('theme can be switched and previewed', async ({ page, context }) => {
  await login(page);
  await page.click('[data-tab="themes"]');
  await page.click('[data-theme-activate="light-gallery"]');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light-gallery');
  const pub = await context.newPage();
  await pub.goto('/');
  await expect(pub.locator('link[data-theme-tokens]')).toHaveAttribute('href', /light-gallery/);
  // switch back so other tests see the default theme
  await page.click('[data-theme-activate="dark-studio"]');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark-studio');
});

test('styleguide renders every section type', async ({ page }) => {
  await login(page);
  await page.goto('/admin/styleguide');
  for (const cls of ['section-about', 'section-works', 'section-services', 'section-text']) {
    await expect(page.locator(`.${cls}`).first()).toBeAttached();
  }
});

test('upload, replace and reset the favicon', async ({ page, context }) => {
  await login(page);
  const pub = await context.newPage();
  const preview = page.locator('#faviconPreview');
  const save = page.locator('[data-action="save"]');
  let previous = await preview.getAttribute('src');
  for (const color of ['red', 'blue']) {
    await page.locator('#faviconFile').setInputFiles({
      name: 'logo.svg',
      mimeType: 'image/svg+xml',
      buffer: Buffer.from(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><circle cx="16" cy="16" r="16" fill="${color}"/></svg>`),
    });
    await expect(preview).not.toHaveAttribute('src', previous);
    await expect(preview).toHaveAttribute('src', /^\/uploads\/originals\/.*\.png$/);
    previous = await preview.getAttribute('src');
    await save.click();
    await expect(page.locator('#dirtyBadge')).toBeHidden();
    await pub.goto('/');
    await expect(pub.locator('link[rel="icon"]')).toHaveAttribute('href', previous);
  }
  await page.getByRole('button', { name: 'Use default', exact: true }).click();
  await save.click();
  await expect(page.locator('#dirtyBadge')).toBeHidden();
  await pub.reload();
  await expect(pub.locator('link[rel="icon"]')).toHaveAttribute('href', '/favicon.svg');
});
