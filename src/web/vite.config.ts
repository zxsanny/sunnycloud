import { fileURLToPath } from 'node:url';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { svelteTesting } from '@testing-library/svelte/vite';
import tailwindcss from '@tailwindcss/vite';
import { loadEnv } from 'vite';
import { defineConfig } from 'vitest/config';
import pkg from './package.json' with { type: 'json' };
import { thirdPartyNotices } from './scripts/notices.mjs';
import { resolveWebVersion } from './scripts/version.mjs';

// Where the dev server proxies /api: VITE_PROXY_TARGET from the environment or a .env file (Bun and Vite both read it).
const proxyTarget =
  process.env.VITE_PROXY_TARGET ??
  loadEnv('development', process.cwd(), 'VITE_').VITE_PROXY_TARGET ??
  'http://127.0.0.1:8080';

// The build-time switch of the /vault route (E-26/c18): unset or 0 (every v1.0 and v1.1 release build) resolves
// `$vault-page` to the "not available in this version" placeholder, 1 to the v1.2 vault page (E-26/n01). The vault page
// is never in the module graph of a build made without it, so no setting, query or stored value can reach it at run time.
const vaultFlag = process.env.WEB_VAULT_PAGE ?? '0';
if (vaultFlag !== '0' && vaultFlag !== '1') {
  throw new Error(`WEB_VAULT_PAGE must be 0 or 1, not "${vaultFlag}"`);
}
const vaultPage =
  vaultFlag === '1' ? './src/pages/VaultPageV12.svelte' : './src/pages/VaultPage.svelte';

// The version of `X-Sunnycloud-Client: web/<version>` (AZ-4421): the api image's release version (IMAGE_VERSION, the
// VERSION build argument of deploy/docker/api.Dockerfile), else package.json's. A differing WEB_VERSION fails the build.
const clientVersion = resolveWebVersion(process.env, pkg.version);

export default defineConfig({
  plugins: [
    tailwindcss(),
    svelte(),
    svelteTesting(),
    // third-party-licences.txt in every production build (owner decision D36, scripts/notices.mjs).
    thirdPartyNotices(fileURLToPath(new URL('.', import.meta.url)), {
      vaultPage: vaultFlag === '1',
    }),
  ],
  resolve: {
    // `$word-file` has a node_modules of its own beside it; the page takes one engine.
    dedupe: ['@betteroffice/docx', 'fflate'],
    alias: {
      $lib: fileURLToPath(new URL('./src/lib', import.meta.url)),
      // Output of scripts/build-wasm.sh (gitignored).
      $wasm: fileURLToPath(new URL('./wasm/pkg', import.meta.url)),
      '$vault-wasm': fileURLToPath(new URL('./wasm/vault', import.meta.url)),
      // The save of the server's Word engine, for edits that outlived their room.
      '$word-file': fileURLToPath(new URL('../word/src/word.ts', import.meta.url)),
      '$excel-wasm': fileURLToPath(new URL('./wasm/excel', import.meta.url)),
      '$vault-page': fileURLToPath(new URL(vaultPage, import.meta.url)),
    },
  },
  define: {
    __APP_VERSION__: JSON.stringify(clientVersion),
    __VAULT_PAGE__: JSON.stringify(vaultFlag === '1'),
  },
  build: {
    target: 'esnext',
    // The oldest browsers Tailwind CSS 4 runs in: Vite's CSS step then writes light-dark(), which they do not know, as
    // plain variables.
    cssTarget: ['chrome111', 'safari16.4', 'firefox128'],
    // Fonts must stay separate files: a data: URL would break the CSP.
    assetsInlineLimit: 0,
  },
  worker: { format: 'es' },
  server: {
    // No changeOrigin: the browser's own Origin and Host must stay equal for the server's CSRF check.
    proxy: { '/api': proxyTarget },
  },
  test: {
    environment: 'jsdom',
    setupFiles: ['./tests/setup.ts'],
    globalSetup: ['./tests/support/globalSetup.ts'],
    include: ['src/**/*.test.ts', 'tests/**/*.test.ts'],
    // The transfer tests hash megabytes with WASM and wait up to 15 s for a state, while the CI job runs a production
    // build beside them on four shared vCPUs: the 5 s default failed one 160 ms test there. The bound is for a hang.
    testTimeout: 30_000,
    // Bun: the `forks` pool does not start (its child process has no `channel.unref`), and 18 threads in one process
    // hang. scripts/test.sh runs several of these processes, never more than 18 threads in all (owner, 2026-12-22;
    // _docs/00_problem/restrictions.md).
    pool: 'threads',
    maxWorkers: 4,
    hookTimeout: 30_000,
  },
});
