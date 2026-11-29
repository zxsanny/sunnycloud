import { createHash, createPublicKey } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { defineConfig } from '@playwright/test';

// The web suites of the test stack's `web` profile (AZ-3950; tests/run.sh --profile web runs them in the `browsers`
// container). Chromium and Firefox run every suite; WebKit runs only the cases tagged @webkit (inline-render and
// header checks: Playwright WebKit is not Safari). One worker: the cases share the stack's single api process and
// the mock provider, and the group X cases (database outage) must not overlap others.
const results = process.env.E2E_RESULTS_DIR ?? '/results';
const intermediate = process.env.E2E_CHROMIUM_TRUST ?? '/certs/intermediate.pem';

/**
 * Chromium reads no file trust store on Linux. `--ignore-certificate-errors-spki-list` with the key of Caddy's
 * intermediate CA (the one that signs the site certificate) makes it ignore any certificate error (issuer, name,
 * expiry) for a chain that holds that key; it checks neither issuer nor host name itself. The global setup's Node TLS
 * check against Caddy's root alone verifies the chain and the host name once per run.
 */
function chromiumTrust(): string[] {
  if (!existsSync(intermediate)) return [];
  const spki = createPublicKey(readFileSync(intermediate)).export({ type: 'spki', format: 'der' });
  return [
    `--ignore-certificate-errors-spki-list=${createHash('sha256').update(spki).digest('base64')}`,
  ];
}

export default defineConfig({
  testDir: './tests/e2e',
  testMatch: '**/*.spec.ts',
  outputDir: join(results, 'web', 'test-results'),
  globalSetup: './tests/e2e/harness/globalSetup.ts',
  globalTeardown: './tests/e2e/harness/globalTeardown.ts',
  reporter: [['list'], ['./tests/e2e/harness/csvReporter.ts']],
  workers: 1,
  fullyParallel: false,
  retries: 0,
  timeout: 120_000,
  globalTimeout: 45 * 60_000,
  expect: { timeout: 15_000 },
  use: {
    baseURL: process.env.E2E_BASE_URL ?? 'https://sunnycloud.test',
    acceptDownloads: true,
    actionTimeout: 30_000,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    {
      name: 'chromium',
      use: { browserName: 'chromium', launchOptions: { args: chromiumTrust() } },
    },
    { name: 'firefox', use: { browserName: 'firefox' } },
    { name: 'webkit', use: { browserName: 'webkit' }, grep: /@webkit/ },
  ],
});
