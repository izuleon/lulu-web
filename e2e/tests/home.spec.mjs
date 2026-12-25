import { expect, test } from '@playwright/test';

test.describe('home page', () => {
  test('renders server-side with nav, sections and contact', async ({ page }) => {
    await page.goto('/');
    await expect(page.locator('header .brand-name, .navbar-brand').first()).toBeVisible();
    await expect(page.locator('section.hero')).toBeVisible();
    await expect(page.locator('#contact')).toBeAttached();
    await expect(page.locator('.work-card').first()).toBeVisible();
    // Every image has alt text (decorative ones use alt="").
    const missingAlt = await page.locator('img:not([alt])').count();
    expect(missingAlt).toBe(0);
    // Skip link is the first focusable element.
    await page.keyboard.press('Tab');
    await expect(page.locator(':focus')).toHaveAttribute('href', '#main');
  });

  test('category pills filter the grid', async ({ page }) => {
    await page.goto('/');
    const pills = page.locator('.filter-btn');
    const total = await page.locator('.work-col:visible').count();
    expect(total).toBeGreaterThan(1);
    await pills.nth(1).click();
    await expect(pills.nth(1)).toHaveAttribute('aria-pressed', 'true');
    const filtered = await page.locator('.work-col:visible').count();
    expect(filtered).toBeLessThan(total);
    await pills.first().click();
    await expect(page.locator('.work-col:visible')).toHaveCount(total);
  });

  test('a card opens the modal with a shareable URL; Escape closes it', async ({ page }) => {
    await page.goto('/');
    const firstTitle = (await page.locator('.work-card h3, .work-card .card-title').first().innerText()).trim();
    await page.locator('[data-open-work]').first().click();
    const modal = page.locator('#workModal');
    await expect(modal).toBeVisible();
    await expect(page.locator('#modalTitle')).toHaveText(firstTitle);
    await expect(page).toHaveURL(/\/work\/[a-z0-9-]+$/);
    // Bootstrap ignores Escape while the fade-in runs; it focuses the
    // dialog once fully shown.
    await expect(modal).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(modal).toBeHidden();
    await expect(page).toHaveURL(/\/$/);
  });
});

test('work detail page works without JS-driven modal', async ({ page }) => {
  await page.goto('/');
  const href = await page.locator('[data-open-work]').first().getAttribute('href');
  await page.goto(href);
  await expect(page.locator('h1')).toBeVisible();
  await expect(page.locator('link[rel="canonical"]')).toHaveAttribute('href', new RegExp(`${href}$`));
});

test('unknown page shows the themed 404', async ({ page }) => {
  const res = await page.goto('/definitely-not-here');
  expect(res.status()).toBe(404);
  await expect(page.locator('h1')).toBeVisible();
});
