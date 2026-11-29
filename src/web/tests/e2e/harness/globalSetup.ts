import { readFileSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { connect } from 'node:tls';
import { request } from '@playwright/test';
import { bootstrapAdmin, restoreGolden } from './accounts';
import { createCtl } from './ctl.mjs';
import { settings, STATE_FILE, webDir, type HarnessState } from './env';

const TLS_TIMEOUT_MS = 15_000;

/**
 * Once per run: the stack answers through Caddy with a certificate of Caddy's CA (the exported root, nothing else
 * trusted) and TLS 1.3; the install goes back to the golden snapshot; its first admin is made with the setup token.
 * The admin creates every test's invite. The policy Caddy sends for `/` is kept for the probe pages.
 */
export default async function globalSetup(): Promise<void> {
  rmSync(join(webDir(), STATE_FILE), { force: true });
  const host = new URL(settings.baseUrl).hostname;
  const protocol = await tlsProtocol(host, readFileSync(settings.caFile, 'utf8'));
  if (protocol !== 'TLSv1.3') throw new Error(`${host} negotiated ${protocol}, not TLSv1.3`);

  const ctl = createCtl();
  await restoreGolden(ctl);
  const adminId = await bootstrapAdmin(ctl);

  const api = await request.newContext({ baseURL: settings.baseUrl });
  const index = await api.get('/');
  const csp = index.headers()['content-security-policy'];
  await api.dispose();
  if (index.status() !== 200 || !csp)
    throw new Error(`GET / answered ${index.status()} with policy ${String(csp)}`);

  const state: HarnessState = { adminId, csp };
  writeFileSync(join(webDir(), STATE_FILE), JSON.stringify(state));
}

/** The negotiated protocol of a TLS connection to `host:443` that trusts only `ca`; throws on any certificate error. */
function tlsProtocol(host: string, ca: string): Promise<string | null> {
  return new Promise((resolve, reject) => {
    const socket = connect(
      { host, port: 443, servername: host, ca, timeout: TLS_TIMEOUT_MS },
      () => {
        const protocol = socket.getProtocol();
        socket.end();
        resolve(protocol);
      },
    );
    socket.on('timeout', () => socket.destroy(new Error(`TLS connection to ${host} timed out`)));
    socket.on('error', reject);
  });
}
