// Usage: node weigh.mjs <url> — total bytes / requests for one page load
// (desktop 1280px, cold cache). Used for context/pages/home.md.
import { chromium } from '@playwright/test';
const url = process.argv[2];
const browser = await chromium.launch();
for (const [name, width] of [['desktop', 1280], ['mobile', 390]]) {
  const page = await browser.newPage({ viewport: { width, height: 900 } });
  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Network.enable');
  let bytes = 0, requests = 0, images = 0;
  cdp.on('Network.loadingFinished', (e) => { bytes += e.encodedDataLength; requests++; });
  cdp.on('Network.responseReceived', (e) => { if (e.type === 'Image') images++; });
  await page.goto(url, { waitUntil: 'networkidle' });
  await page.evaluate(() => window.scrollTo(0, document.body.scrollHeight));
  await page.waitForTimeout(1500);
  await page.waitForLoadState('networkidle');
  console.log(`${name}: ${(bytes / 1024 / 1024).toFixed(2)} MB, ${requests} requests, ${images} images`);
  await page.close();
}
await browser.close();
