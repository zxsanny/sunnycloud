// AZ-3948 (E-26/c18): the /vault route of a v1.0 build is the "not available in this version" placeholder and the
// bundle holds no vault code; only the build-time switch SUNNYCLOUD_WEB_VAULT=1 (vite.config.ts) routes it to the
// v1.2 vault page. The build cases make real production builds into temporary folders, as bundle.test.ts does.
import { execFileSync } from 'node:child_process';
import { mkdtempSync, readdirSync, readFileSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { render, screen } from '@testing-library/svelte';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { matchRoute } from '$lib/router';
import { routes } from '../src/app/routes';

// Vitest runs from the project root.
const root = process.cwd();
// The placeholder's own sentence: "not available in this version" alone is also a row-menu tooltip of the files page.
const PLACEHOLDER = 'The vault is not available in this version.';

/** What gives vault code away in a build: the vault page's root attribute and the vault-core crate (glue or WASM). */
const VAULT_MARKERS = ['data-vault-page', 'vault_core', 'vault-core'];

interface OutputFile {
  /** Path inside the build folder, e.g. `assets/index-x.js`. */
  name: string;
  /** The bytes as latin1 text, so a marker inside a WASM binary is found as well. */
  text: string;
}

/** The build-output check of AC-2: every vault file and every file that carries vault code, one line each. */
function vaultFindings(files: OutputFile[]): string[] {
  const findings: string[] = [];
  for (const file of files) {
    if (/vault/i.test(file.name)) findings.push(`${file.name}: a vault file`);
    for (const marker of VAULT_MARKERS) {
      if (file.text.includes(marker)) findings.push(`${file.name}: contains ${marker}`);
    }
  }
  return findings;
}

function readOutput(out: string): OutputFile[] {
  return readdirSync(out, { recursive: true, encoding: 'utf8' })
    .filter((name) => statSync(join(out, name)).isFile())
    .map((name) => ({ name, text: readFileSync(join(out, name)).toString('latin1') }));
}

/** The scripts holding `text`, each as its name and a short excerpt around the match, so a failure stays readable. */
function scriptsWith(files: OutputFile[], text: string): string[] {
  return files
    .filter((file) => file.name.endsWith('.js') && file.text.includes(text))
    .map((file) => {
      const at = file.text.indexOf(text);
      return `${file.name}: …${file.text.slice(Math.max(0, at - 60), at + text.length + 60)}…`;
    });
}

/** The real build in its own process, as `bun run build` runs it; `flag` undefined leaves the switch unset. */
function build(out: string, flag: string | undefined): void {
  const env = Object.fromEntries(
    Object.entries(process.env).filter(
      ([name]) => !name.startsWith('VITEST') && name !== 'SUNNYCLOUD_WEB_VAULT',
    ),
  );
  execFileSync(
    process.execPath,
    [join(root, 'node_modules/vite/bin/vite.js'), 'build', '--outDir', out, '--emptyOutDir'],
    {
      cwd: root,
      env: {
        ...env,
        NODE_ENV: 'production',
        ...(flag === undefined ? {} : { SUNNYCLOUD_WEB_VAULT: flag }),
      },
      stdio: 'pipe',
    },
  );
}

describe('the /vault route of this build (made without SUNNYCLOUD_WEB_VAULT)', () => {
  afterEach(() => {
    localStorage.clear();
    history.replaceState(null, '', '/');
    vi.unstubAllEnvs();
    vi.resetModules();
  });

  it('shows "not available in this version" and no vault page (AC-1)', () => {
    // Arrange
    const page = matchRoute(routes, '/vault')?.route.component;
    expect(page).toBeDefined();

    // Act
    const { container } = render(page as NonNullable<typeof page>);

    // Assert
    expect(screen.getByText(/The vault is not available in this version\./)).toBeInTheDocument();
    expect(container.querySelector('[data-vault-page]')).toBeNull();
  });

  it.each([
    { name: 'a query parameter', set: () => history.replaceState(null, '', '/vault?vault=1') },
    {
      name: 'the switch as a query parameter',
      set: () => history.replaceState(null, '', '/vault?SUNNYCLOUD_WEB_VAULT=1'),
    },
    { name: 'a stored preference', set: () => localStorage.setItem('vault', '1') },
    { name: 'the switch at run time', set: () => vi.stubEnv('SUNNYCLOUD_WEB_VAULT', '1') },
  ])('keeps the placeholder with $name set before the routes load (AC-3)', async ({ set }) => {
    // Arrange
    set();
    vi.resetModules();

    // Act
    const fresh = await import('../src/app/routes');
    const { matchRoute: match } = await import('$lib/router');
    const placeholder = (await import('../src/pages/VaultPage.svelte')).default;
    const vaultPage = (await import('../src/pages/VaultPageV12.svelte')).default;

    // Assert
    const page = match(fresh.routes, '/vault')?.route.component;
    expect(page).toBe(placeholder);
    expect(page).not.toBe(vaultPage);
  });
});

describe('the build output of the /vault route (IT-16-19)', () => {
  let off: OutputFile[];
  let on: OutputFile[];
  const dirs: string[] = [];

  beforeAll(() => {
    const offDir = mkdtempSync(join(tmpdir(), 'sunnycloud-web-v10-'));
    const onDir = mkdtempSync(join(tmpdir(), 'sunnycloud-web-vault-'));
    dirs.push(offDir, onDir);
    build(offDir, undefined);
    build(onDir, '1');
    off = readOutput(offDir);
    on = readOutput(onDir);
  }, 240_000);

  afterAll(() => {
    for (const dir of dirs) rmSync(dir, { recursive: true, force: true });
  });

  it('holds no vault chunk, no vault WASM and no vault page in a v1.0 build (AC-2)', () => {
    // Act
    const findings = vaultFindings(off);

    // Assert
    expect(off.some((file) => file.name.endsWith('.wasm'))).toBe(true);
    expect(findings).toEqual([]);
  });

  it('builds the placeholder into the v1.0 bundle (AC-1)', () => {
    // Act
    const withPlaceholder = scriptsWith(off, PLACEHOLDER);

    // Assert
    expect(withPlaceholder).not.toEqual([]);
  });

  it('routes /vault to the vault page in a build with the switch on, without the placeholder (AC-3)', () => {
    // Act
    const withVaultPage = scriptsWith(on, 'data-vault-page');
    const withPlaceholder = scriptsWith(on, PLACEHOLDER);

    // Assert
    expect(withVaultPage).not.toEqual([]);
    expect(withPlaceholder).toEqual([]);
  });

  it('fails on the same source with the vault page imported (AC-2, seeded)', () => {
    // Act
    const findings = vaultFindings(on);

    // Assert
    expect(findings.some((line) => line.endsWith('contains data-vault-page'))).toBe(true);
  });

  it('fails on a vault WASM and on vault-core glue added to a v1.0 build (AC-2, seeded)', () => {
    // Arrange
    const seeded = [
      ...off,
      { name: 'assets/vault_core_wasm_bg-Ab12Cd34.wasm', text: '\0asm\x01\0\0\0' },
      {
        name: 'assets/shared-Ef56Gh78.js',
        text: 'new URL("app_bg.wasm",import.meta.url);"vault_core"',
      },
    ];

    // Act
    const findings = vaultFindings(seeded);

    // Assert
    expect(findings).toEqual([
      'assets/vault_core_wasm_bg-Ab12Cd34.wasm: a vault file',
      'assets/shared-Ef56Gh78.js: contains vault_core',
    ]);
  });

  it('refuses a switch value other than 0 or 1 instead of guessing', () => {
    // Arrange
    const dir = mkdtempSync(join(tmpdir(), 'sunnycloud-web-badflag-'));
    dirs.push(dir);

    // Act
    const run = () => build(dir, 'yes');

    // Assert
    expect(run).toThrow(/SUNNYCLOUD_WEB_VAULT must be 0 or 1, not "yes"/);
  });
});
