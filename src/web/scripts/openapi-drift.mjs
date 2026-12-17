// The first half of the client drift gate (AZ-3935 AC-10): the committed snapshot openapi/openapi.json must be the
// server's own document, so a server change that ships without a regenerated client fails the CI web job. The
// second half (ci/web-ci.sh) regenerates the client from the snapshot and fails on any difference.
//
//   bun scripts/openapi-drift.mjs <document.json>    exit 0 when the snapshot equals the document, 1 otherwise
//
// The document comes from the route registry of 11 (`openapi_diff print`, the bytes `sunnycloud openapi` prints).
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const METHODS = ['get', 'put', 'post', 'delete', 'patch', 'head', 'options', 'trace'];

/** Every operation of a parsed document as `METHOD /path` with its JSON text. */
function operations(document) {
  const found = new Map();
  for (const [path, item] of Object.entries(document.paths ?? {})) {
    for (const method of METHODS) {
      if (item[method] !== undefined) {
        found.set(`${method.toUpperCase()} ${path}`, JSON.stringify(item[method]));
      }
    }
  }
  return found;
}

/**
 * Compares the snapshot text with the server's document text (one trailing newline aside). The lists name the
 * operations the server added, removed or changed; `otherChanges` is true when only the rest of the document differs.
 */
export function openapiDrift(snapshotText, serverText) {
  if (snapshotText.trimEnd() === serverText.trimEnd()) {
    return { equal: true, added: [], removed: [], changed: [], otherChanges: false };
  }
  const snapshot = operations(JSON.parse(snapshotText));
  const server = operations(JSON.parse(serverText));
  const added = [...server.keys()].filter((key) => !snapshot.has(key)).sort();
  const removed = [...snapshot.keys()].filter((key) => !server.has(key)).sort();
  const changed = [...server.keys()]
    .filter((key) => snapshot.has(key) && snapshot.get(key) !== server.get(key))
    .sort();
  const otherChanges = added.length + removed.length + changed.length === 0;
  return { equal: false, added, removed, changed, otherChanges };
}

function main(documentPath) {
  const root = new URL('../', import.meta.url);
  const snapshotPath = fileURLToPath(new URL('openapi/openapi.json', root));
  const drift = openapiDrift(
    readFileSync(snapshotPath, 'utf8'),
    readFileSync(documentPath, 'utf8'),
  );
  if (drift.equal) {
    console.log('[openapi-drift] openapi/openapi.json equals the server document');
    return 0;
  }
  console.error('[openapi-drift] FAILED: openapi/openapi.json is not the server document');
  for (const [label, keys] of [
    ['added by the server', drift.added],
    ['removed by the server', drift.removed],
    ['changed by the server', drift.changed],
  ]) {
    for (const key of keys) console.error(`  ${label}: ${key}`);
  }
  if (drift.otherChanges)
    console.error('  the operations are equal; components or metadata differ');
  console.error(
    '  fix: cargo build -p sunnycloud-server --features vault, then `bun run gen:api --refresh <target>/debug/sunnycloud`, commit both',
  );
  return 1;
}

if (process.argv[1] !== undefined && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const documentPath = process.argv[2];
  if (documentPath === undefined) {
    console.error('usage: bun scripts/openapi-drift.mjs <document.json>');
    process.exit(2);
  }
  process.exit(main(documentPath));
}
