import { defineConfig } from '@playwright/test';

// AZ-3671: the web transfer path in one real Chromium, with no server stack. `vite preview` serves the built app and
// the specs answer its API calls from the unit tests' fake servers (tests/support). `bun run test:ui` builds first.
const port = 4173;

export default defineConfig({
  testDir: './tests/ui',
  testMatch: '**/*.ui.spec.ts',
  outputDir: process.env.UI_OUTPUT ?? '/tmp/sunnycloud-web-ui-results',
  reporter: [['list']],
  workers: 1,
  fullyParallel: false,
  retries: 0,
  timeout: 60_000,
  expect: { timeout: 15_000 },
  use: {
    baseURL: `http://localhost:${port}`,
    browserName: 'chromium',
    acceptDownloads: true,
    actionTimeout: 15_000,
    trace: 'retain-on-failure',
  },
  webServer: {
    command: `node node_modules/vite/bin/vite.js preview --port ${port} --strictPort`,
    url: `http://localhost:${port}`,
    reuseExistingServer: true,
    timeout: 30_000,
  },
});
