import { existsSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { TestProject } from 'vitest/node';

export default function setup(project: TestProject) {
  if (!existsSync(join(process.cwd(), 'wasm/pkg/sync_core_wasm_bg.wasm'))) {
    throw new Error(
      'wasm/pkg is missing: run `bun run build:wasm` (needs wasm-pack) before the tests.',
    );
  }
  // The shared builds of this run (support/bundles.ts): a folder only, nothing is built unless a test file asks.
  const bundleRoot = mkdtempSync(join(tmpdir(), 'sunnycloud-web-bundles-'));
  project.provide('bundleRoot', bundleRoot);
  return () => rmSync(bundleRoot, { recursive: true, force: true });
}
