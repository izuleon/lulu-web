// Usage: node capture.mjs <baseUrl> <outDir>
// Full-page screenshots used for before/after comparisons (not a test).
import { chromium } from '@playwright/test';
const [base, out] = process.argv.slice(2);
const browser = await chromium.launch();
for (const [name, w, h] of [['desktop', 1280, 900], ['mobile', 390, 844]]) {
  const page = await browser.newPage({ viewport: { width: w, height: h } });
  await page.goto(base + '/', { waitUntil: 'networkidle' });
  await page.waitForTimeout(500);
  await page.screenshot({ path: `${out}/home-${name}.png`, fullPage: true });
  const card = page.locator('.work-card').first();
  if (await card.count()) {
    await card.click();
    await page.waitForTimeout(700);
    await page.screenshot({ path: `${out}/modal-${name}.png` });
  }
  await page.close();
}
await browser.close();
