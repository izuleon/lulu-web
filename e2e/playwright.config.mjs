// Playwright config. `npx playwright test` builds nothing itself: it starts
// the app via `cargo run` against a throwaway database, resets it and loads
// the shipped seed, so every run starts from the same content.
//
// E2E_DATABASE_URL defaults to the docker-compose test database. Never point
// it at a database you care about: it is wiped (`db reset --yes`).
import { defineConfig, devices } from '@playwright/test';

const port = process.env.E2E_PORT || '8099';
const dbUrl = process.env.E2E_DATABASE_URL || 'postgres://hoopoe:hoopoe@127.0.0.1:5432/hoopoe_test';
export const ADMIN_PASSWORD = process.env.E2E_ADMIN_PASSWORD || 'e2e-password-123';

const env = {
  ...process.env,
  APP_ENV: 'development',
  DATABASE_URL: dbUrl,
  APP_PORT: port,
  SITE_URL: `http://127.0.0.1:${port}`,
  ADMIN_USERNAME: 'admin',
  ADMIN_PASSWORD,
  LOG_LEVEL: 'warn',
  LOGS_DIR: 'target/e2e-logs',
  UPLOADS_DIR: 'target/e2e-uploads',
};

const run = 'cargo run -q --';

export default defineConfig({
  testDir: './tests',
  fullyParallel: false, // tests share one server + DB
  workers: 1,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    trace: 'retain-on-failure',
  },
  projects: [
    { name: 'desktop', use: { ...devices['Desktop Chrome'] } },
    { name: 'mobile', use: { ...devices['Pixel 7'] }, testIgnore: /admin/ },
  ],
  webServer: {
    command: `${run} db reset --yes && ${run} seed --force && ${run} serve`,
    cwd: '..',
    env,
    url: `http://127.0.0.1:${port}/healthz`,
    timeout: 600_000, // first run compiles
    reuseExistingServer: false,
  },
});
