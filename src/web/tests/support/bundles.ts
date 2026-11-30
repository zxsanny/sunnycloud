import { execFileSync } from 'node:child_process';
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { inject } from 'vitest';

declare module 'vitest' {
  export interface ProvidedContext {
    /** A temporary folder for this run's shared builds; `globalSetup.ts` makes it and removes it. */
    bundleRoot: string;
  }
}

// Vitest runs from the project root.
const root = process.cwd();
const BUILD_WAIT_MS = 240_000;

/**
 * The real production build in its own process, as `bun run build` runs it, into `out` (a temporary folder, never
 * `dist`). `vaultFlag` undefined builds with `WEB_VAULT_PAGE` unset, also when the calling shell sets it.
 */
export function viteBuild(out: string, vaultFlag?: string): void {
  const env = Object.fromEntries(
    Object.entries(process.env).filter(
      ([name]) => !name.startsWith('VITEST') && name !== 'WEB_VAULT_PAGE',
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
        ...(vaultFlag === undefined ? {} : { WEB_VAULT_PAGE: vaultFlag }),
      },
      stdio: 'pipe',
    },
  );
}

/**
 * The default release build (`WEB_VAULT_PAGE` unset) of this test run, made once and shared by every test file that
 * asks: the files run in separate workers, so the first one to take the lock folder builds and the others wait for its
 * marker. The folder is removed with the run's temporary folder.
 */
export async function defaultBundle(): Promise<string> {
  const base = inject('bundleRoot');
  const out = join(base, 'default');
  const done = join(base, 'default.done');
  const failed = join(base, 'default.failed');
  try {
    mkdirSync(join(base, 'default.lock'));
  } catch (cause) {
    if ((cause as NodeJS.ErrnoException).code !== 'EEXIST') throw cause;
    return waitForBuild(out, done, failed);
  }
  try {
    viteBuild(out);
  } catch (cause) {
    writeFileSync(failed, String(cause));
    throw cause;
  }
  writeFileSync(done, '');
  return out;
}

/** Another test file is building: its marker says when the folder is ready, or why the build failed. */
async function waitForBuild(out: string, done: string, failed: string): Promise<string> {
  const deadline = Date.now() + BUILD_WAIT_MS;
  while (Date.now() < deadline) {
    if (existsSync(done)) return out;
    if (existsSync(failed)) {
      throw new Error(`The shared production build failed: ${readFileSync(failed, 'utf8')}`);
    }
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
  throw new Error(`The shared production build did not finish within ${BUILD_WAIT_MS / 1000} s.`);
}
