import { readFileSync } from 'node:fs';
import { extname, join } from 'node:path';
import type { BrowserContext } from '@playwright/test';
import { settings } from './env';

/**
 * Probe pages of the harness checks (AC-3, AC-6). They are files of this folder, served by the test itself on the
 * origin under `/__e2e/probe/` (a path the server would answer with the app's index), never part of the bundle the
 * api image ships. Each answer carries the Content-Security-Policy Caddy sent for `/` at the start of the run, so a
 * probe runs under the release policy.
 */
export const PROBE_PREFIX = '/__e2e/probe/';
const PROBE_DIR = join(import.meta.dirname, '..', 'probes');
const TYPES: Record<string, string> = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
};

export async function serveProbes(context: BrowserContext, csp: string): Promise<void> {
  const origin = new URL(settings.baseUrl).origin;
  await context.route(
    (url) => url.origin === origin && url.pathname.startsWith(PROBE_PREFIX),
    async (route) => {
      const name = new URL(route.request().url()).pathname.slice(PROBE_PREFIX.length);
      const type = TYPES[extname(name)];
      if (!/^[a-z0-9-]+\.(html|js)$/.test(name) || type === undefined) {
        await route.fulfill({ status: 404, body: 'no such probe' });
        return;
      }
      await route.fulfill({
        status: 200,
        headers: {
          'Content-Type': type,
          'Content-Security-Policy': csp,
          'Cache-Control': 'no-store',
        },
        body: readFileSync(join(PROBE_DIR, name)),
      });
    },
  );
}

export function probeUrl(name: string): string {
  return `${PROBE_PREFIX}${name}`;
}
