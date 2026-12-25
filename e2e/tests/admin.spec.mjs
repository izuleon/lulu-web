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
