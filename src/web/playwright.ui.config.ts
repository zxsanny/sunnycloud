import { defineConfig } from '@playwright/test';

// AZ-3671: the web transfer path in one real Chromium, with no server stack. `vite preview` serves the built app and
// the specs answer its API calls from the unit tests' fake servers (tests/support). The build goes to a folder of its
// own, never src/web/dist (AZ-4443: a local run must not touch a folder anything serves).
// The vault page is only in a build of its own (WEB_VAULT_PAGE, vite.config.ts): tests/ui/vault.ui.spec.ts uses it.
const vite = 'node node_modules/vite/bin/vite.js';

function served(port: number, dist: string, vaultPage: '0' | '1') {
  const out = `node_modules/.cache/${dist}`;
  return {
    command: `${vite} build --outDir ${out} --emptyOutDir && ${vite} preview --outDir ${out} --port ${port} --strictPort`,
    url: `http://localhost:${port}`,
    env: { WEB_VAULT_PAGE: vaultPage },
    reuseExistingServer: false,
    timeout: 120_000,
  };
}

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
    baseURL: 'http://localhost:4173',
    browserName: 'chromium',
    acceptDownloads: true,
    actionTimeout: 15_000,
    trace: 'retain-on-failure',
  },
  webServer: [served(4173, 'ui-dist', '0'), served(4174, 'ui-dist-vault', '1')],
});
