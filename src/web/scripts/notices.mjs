// The web app's third-party notices (owner decision D36): every production build emits third-party-licences.txt with
// the npm packages reachable from package.json `dependencies` (each with its licence file), followed by the notices of
// the Rust crates the WASM links and the hand-written web entries, which src/web/scripts/build-wasm.sh writes to
// wasm/pkg/rust-licences.txt; a build with the vault page takes wasm/vault/rust-licences.txt, which names the crates
// of both modules. A build without that file fails: notices are never silently incomplete. The dev server
// serves the same text, with a note in place of the Rust part when build:wasm has not run.
// Listing every runtime `dependencies` entry may list a package that only the build uses (tailwindcss): more than ships,
// never less. Entries have the shape of scripts/licences/notices.sh, which scripts/licences/check-notices.sh reads.

import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';

export const NOTICES_FILE = 'third-party-licences.txt';

const RULE = '='.repeat(78);
const THIN = '-'.repeat(78);
const LICENCE_FILE = /^(licen[cs]e|copying)([.-]|$)/i;

/** The folder of package `name` as Node resolves it from `fromDir`: the nearest node_modules/<name> upwards. */
function packageDir(name, fromDir) {
  let dir = fromDir;
  for (;;) {
    const candidate = join(dir, 'node_modules', name);
    if (existsSync(join(candidate, 'package.json'))) return candidate;
    const parent = dirname(dir);
    if (parent === dir) return null;
    dir = parent;
  }
}

function readJson(path) {
  return JSON.parse(readFileSync(path, 'utf8'));
}

/** The text of the package's licence files, or a line naming its declared licence when it ships none. */
function licenceText(dir, licence) {
  // `LICENSES/` (REUSE) holds those of what is inside: fonts, and the crates of a WASM file.
  const inside = existsSync(join(dir, 'LICENSES')) ? readdirSync(join(dir, 'LICENSES')) : [];
  const files = [
    ...readdirSync(dir)
      .filter((name) => LICENCE_FILE.test(name))
      .sort(),
    ...inside.sort().map((name) => join('LICENSES', name)),
  ];
  if (files.length === 0) return `Licence: ${licence} (the package ships no licence file)\n`;
  return files.map((name) => readFileSync(join(dir, name), 'utf8').trimEnd() + '\n').join('\n');
}

/** Every package reachable from `dependencies` of webDir/package.json, sorted by name, each once per version. */
export function npmPackages(webDir) {
  const found = new Map();
  const queue = Object.keys(readJson(join(webDir, 'package.json')).dependencies ?? {}).map(
    (name) => ({
      name,
      from: webDir,
    }),
  );
  while (queue.length > 0) {
    const { name, from } = queue.shift();
    const dir = packageDir(name, from);
    if (dir === null)
      throw new Error(`third-party notices: ${name} is not installed (bun install)`);
    const pkg = readJson(join(dir, 'package.json'));
    const key = `${pkg.name}@${pkg.version}`;
    if (found.has(key)) continue;
    const licence = typeof pkg.license === 'string' ? pkg.license : 'not declared';
    found.set(key, { name: pkg.name, version: pkg.version, licence, dir });
    for (const dependency of Object.keys(pkg.dependencies ?? {}))
      queue.push({ name: dependency, from: dir });
  }
  return [...found.values()].sort(
    (a, b) => a.name.localeCompare(b.name) || a.version.localeCompare(b.version),
  );
}

/** The npm part of the notices: one entry per package. */
export function npmNotices(webDir) {
  return npmPackages(webDir)
    .map(
      ({ name, version, licence, dir }) =>
        `${RULE}\n${name} ${version} (${licence})\nUsed by: ${name} ${version}\n${THIN}\n${licenceText(dir, licence)}`,
    )
    .join('\n');
}

/** The whole file: the npm entries, then the Rust crates. Throws without those when `requireRust` is set. */
export function noticesText(webDir, { requireRust, vaultPage }) {
  const rustFile = join(webDir, 'wasm', vaultPage ? 'vault' : 'pkg', 'rust-licences.txt');
  let rust;
  if (existsSync(rustFile)) {
    rust = readFileSync(rustFile, 'utf8');
  } else if (requireRust) {
    throw new Error(
      `third-party notices: ${rustFile} is missing; run the web package's build:wasm first`,
    );
  } else {
    rust = `\n${RULE}\nRust crates\n${THIN}\nNot listed in this development server: run build:wasm.\n`;
  }
  return `Third-party software in the sunnycloud web app\n\n${npmNotices(webDir)}\n${rust}`;
}

/** The Vite plugin: emits the file into every production build and serves it from the dev server. */
export function thirdPartyNotices(webDir, { vaultPage }) {
  return {
    name: 'sunnycloud-third-party-notices',
    configureServer(server) {
      server.middlewares.use(`/${NOTICES_FILE}`, (_request, response) => {
        response.setHeader('Content-Type', 'text/plain; charset=utf-8');
        response.end(noticesText(webDir, { requireRust: false, vaultPage }));
      });
    },
    generateBundle() {
      this.emitFile({
        type: 'asset',
        fileName: NOTICES_FILE,
        source: noticesText(webDir, { requireRust: true, vaultPage }),
      });
    },
  };
}
