import { mkdirSync } from 'node:fs';
import { join } from 'node:path';

/** Settings of the web suites; the `browsers` service of tests/compose.test.yml sets them. */
export const settings = {
  baseUrl: process.env.E2E_BASE_URL ?? 'https://sunnycloud.test',
  idpUrl: process.env.E2E_IDP_URL ?? 'http://idp.test:9000',
  caFile: process.env.E2E_CA_FILE ?? '/certs/root.pem',
  resultsDir: process.env.E2E_RESULTS_DIR ?? '/results',
};

/** The folder of the web run's own files (state, downloads, test output) under the results directory. */
export function webDir(...parts: string[]): string {
  const dir = join(settings.resultsDir, 'web', ...parts);
  mkdirSync(dir, { recursive: true });
  return dir;
}

export const STATE_FILE = 'harness-state.json';

/** What the global setup leaves for the tests: the first admin, who creates every test's invite. */
export interface HarnessState {
  adminId: string;
  csp: string;
}
