import { defineConfig } from '@playwright/test';

// AZ-3671: the web transfer path in one real Chromium, with no server stack. `vite preview` serves the built app and
// the specs answer its API calls from the unit tests' fake servers (tests/support). The build goes to a folder of its
// own, never src/web/dist (AZ-4443: a local run must not touch a folder anything serves).
const port = 4173;
const dist = 'node_modules/.cache/ui-dist';
const vite = 'node node_modules/vite/bin/vite.js';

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
    command: `${vite} build --outDir ${dist} --emptyOutDir && ${vite} preview --outDir ${dist} --port ${port} --strictPort`,
    url: `http://localhost:${port}`,
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
