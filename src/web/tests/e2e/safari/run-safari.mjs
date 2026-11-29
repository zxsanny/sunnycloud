#!/usr/bin/env node
// Safari runner of the web suites (AZ-3950 AC-3, AC-4): the smoke case and the heap series through `safaridriver`
// (W3C WebDriver) on the owner Mac. Playwright WebKit is not Safari (environment.md "Client drivers"), so this does
// not use Playwright. Off a Mac, or without safaridriver, every case is NOT-RUN(HW-DEVICE), never PASS.
//
//   node tests/e2e/safari/run-safari.mjs [--append] [--results <dir>]
//
// On the Mac it needs the stack of the `lan` profile (a certificate Safari trusts) and these variables:
// SUNNYCLOUD_URL (the stack's public URL), E2E_IDP_URL (the mock provider), E2E_CTL_URL and E2E_CTL_TOKEN_FILE
// (e2e-ctl). The smoke case restores the golden snapshot first, so run it against a stack no other suite is using.
// Rows go to <results>/report.csv and not-run.csv (appended with --append); exit 1 when a case failed.
import { spawn, spawnSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { createCtl } from '../harness/ctl.mjs';
import {
  csvLine,
  mapSafariResult,
  NOT_RUN_COLUMNS,
  notRunOf,
  REPORT_COLUMNS,
  summaryLines,
} from './results.mjs';

const DRIVER_PORT = 4445;
const STEP_TIMEOUT_MS = 30_000;
const HEAP_INTERVAL_MS = 5000;
const HEAP_BYTES = 64 * 1024 * 1024;
const HEAP_BACK_MAX = 16 * 1024 * 1024;
const CASES = [
  [
    'safari/run-safari.mjs::AC-1 smoke: sign in through mock-idp, list the root folder [safari]',
    'smoke',
    smoke,
  ],
  [
    'safari/run-safari.mjs::AC-3 heap series, vmmap footprint (weak evidence) [safari]',
    'heap',
    heapSeries,
  ],
];

const args = process.argv.slice(2);
const resultsDir = valueOf('--results') ?? process.env.E2E_RESULTS_DIR ?? 'e2e-results';
const append = args.includes('--append');

function valueOf(flag) {
  const at = args.indexOf(flag);
  return at >= 0 ? args[at + 1] : undefined;
}

function hostFacts() {
  const mac = process.platform === 'darwin';
  const found = mac ? spawnSync('/usr/bin/which', ['safaridriver'], { encoding: 'utf8' }) : null;
  const safaridriver = found && found.status === 0 ? found.stdout.trim() : null;
  return { mac, safaridriver };
}

async function main() {
  const host = hostFacts();
  const rows = [];
  if (!host.mac || !host.safaridriver) {
    for (const [id, name] of CASES) rows.push(mapSafariResult(id, name, host, null));
  } else {
    let driver = null;
    try {
      driver = await startDriver(host.safaridriver);
    } catch (error) {
      // The Mac is there but its driver did not start: every case FAILs with the reason (never a pass).
      const reason = `safaridriver did not start: ${String(error?.message ?? error)}`;
      for (const [id, name] of CASES)
        rows.push(mapSafariResult(id, name, host, { passed: false, ms: 0, error: reason }));
    }
    if (driver) {
      try {
        for (const [id, name, run] of CASES)
          rows.push(mapSafariResult(id, name, host, await timed(run)));
      } finally {
        driver.kill('SIGTERM');
      }
    }
  }
  writeRows(rows);
  for (const line of summaryLines(rows)) console.log(`[safari] ${line}`);
  for (const row of rows) console.log(`[safari] ${row.result} ${row.id} ${row.message}`);
  return rows.some((row) => row.result === 'FAIL') ? 1 : 0;
}

async function timed(run) {
  const started = Date.now();
  try {
    const detail = await run();
    return { passed: true, ms: Date.now() - started, detail };
  } catch (error) {
    return { passed: false, ms: Date.now() - started, error: String(error?.stack ?? error) };
  }
}

function writeRows(rows) {
  const report = join(resultsDir, 'report.csv');
  const notRun = join(resultsDir, 'not-run.csv');
  const lines = rows.map((r) => csvLine([r.id, r.name, r.ms, r.result, r.message]));
  const notRunLines = rows.flatMap((r) => {
    const parsed = r.result === 'SKIP' ? notRunOf(r.message) : null;
    return parsed ? [csvLine([r.id, parsed.code, parsed.reason])] : [];
  });
  writeTable(report, REPORT_COLUMNS, lines);
  writeTable(notRun, NOT_RUN_COLUMNS, notRunLines);
}

function writeTable(path, columns, lines) {
  const kept =
    append && existsSync(path)
      ? readFileSync(path, 'utf8').trimEnd().split('\n')
      : [csvLine(columns)];
  writeFileSync(path, [...kept, ...lines].join('\n') + '\n');
}

// --- WebDriver -------------------------------------------------------------------------------------------------

async function startDriver(path) {
  const driver = spawn(path, ['--port', String(DRIVER_PORT)], {
    stdio: ['ignore', 'inherit', 'inherit'],
  });
  const deadline = Date.now() + STEP_TIMEOUT_MS;
  for (;;) {
    const answer = await fetch(`http://127.0.0.1:${DRIVER_PORT}/status`).catch((error) => ({
      error,
    }));
    if (answer.ok) return driver;
    if (Date.now() > deadline)
      throw new Error(`safaridriver did not answer on ${DRIVER_PORT}: ${String(answer.error)}`);
    await pause(250);
  }
}

async function wd(method, path, body) {
  const answer = await fetch(`http://127.0.0.1:${DRIVER_PORT}${path}`, {
    method,
    headers: { 'Content-Type': 'application/json' },
    body: body === undefined ? undefined : JSON.stringify(body),
    signal: AbortSignal.timeout(STEP_TIMEOUT_MS),
  });
  const json = await answer.json();
  if (!answer.ok)
    throw new Error(`WebDriver ${method} ${path}: ${answer.status} ${JSON.stringify(json.value)}`);
  return json.value;
}

async function withSession(run) {
  const { sessionId } = await wd('POST', '/session', {
    capabilities: { alwaysMatch: { browserName: 'safari' } },
  });
  const session = {
    go: (url) => wd('POST', `/session/${sessionId}/url`, { url }),
    url: () => wd('GET', `/session/${sessionId}/url`),
    run: (script, ...scriptArgs) =>
      wd('POST', `/session/${sessionId}/execute/async`, { script, args: scriptArgs }),
    find: async (xpath) => {
      const found = await waitFor(async () => {
        const list = await wd('POST', `/session/${sessionId}/elements`, {
          using: 'xpath',
          value: xpath,
        });
        return list[0] ?? null;
      }, `element ${xpath}`);
      return Object.values(found)[0];
    },
    click: (element) => wd('POST', `/session/${sessionId}/element/${element}/click`, {}),
  };
  try {
    return await run(session);
  } finally {
    // A failed cleanup is logged, never put in place of the case's own result or error.
    await wd('DELETE', `/session/${sessionId}`).catch((error) =>
      console.log(`[safari] closing session ${sessionId} failed: ${String(error)}`),
    );
  }
}

async function waitFor(probe, what) {
  const deadline = Date.now() + STEP_TIMEOUT_MS;
  for (;;) {
    const value = await probe();
    if (value) return value;
    if (Date.now() > deadline) throw new Error(`timed out waiting for ${what}`);
    await pause(250);
  }
}

function pause(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

// --- Cases -----------------------------------------------------------------------------------------------------

function stackUrls() {
  const base = process.env.SUNNYCLOUD_URL ?? process.env.E2E_BASE_URL;
  const idp = process.env.E2E_IDP_URL;
  if (!base || !idp) throw new Error('SUNNYCLOUD_URL and E2E_IDP_URL are required on the Mac');
  return { base: base.replace(/\/$/, ''), idp: idp.replace(/\/$/, '') };
}

/** The golden snapshot, its first admin (alice, by the setup token), an invite, and bob as the mock's user. */
async function inviteForBob(base, idp) {
  const ctl = createCtl();
  await ctl.call('db-restore', { snapshot: 'golden' });
  const [status] = await ctl.waitReady(90);
  if (status !== 200) throw new Error('the stack is not ready after the restore');
  const setupToken = await ctl.operatorToken('admin', 'setup-token');
  const adminId = await signInWithoutBrowser(base, setupToken, 'alice');
  const invite = await ctl.operatorToken('admin', 'invite', '--admin', adminId, 'create');
  const control = await fetch(`${idp}/__control/user`, {
    method: 'POST',
    body: JSON.stringify({ user: 'bob' }),
  });
  if (!control.ok) throw new Error(`mock-idp control answered ${control.status}`);
  return invite;
}

async function signInWithoutBrowser(base, setupToken, subject) {
  const cookies = new Map();
  const keep = (answer) => {
    for (const line of answer.headers.getSetCookie()) {
      const [pair] = line.split(';');
      const at = pair.indexOf('=');
      cookies.set(pair.slice(0, at), pair.slice(at + 1));
    }
  };
  const cookie = () => [...cookies].map(([k, v]) => `${k}=${v}`).join('; ');
  const started = await fetch(`${base}/api/v1/auth/login-attempts`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      provider: 'oidc',
      return_to: '/',
      client_kind: 'web',
      setup_token: setupToken,
    }),
  });
  if (started.status !== 201) throw new Error(`login-attempts answered ${started.status}`);
  keep(started);
  const authorize = new URL((await started.json()).authorization_url);
  authorize.searchParams.set('login_hint', subject);
  const consent = await fetch(authorize, { redirect: 'manual' });
  const callback = await fetch(consent.headers.get('location'), {
    redirect: 'manual',
    headers: { Cookie: cookie() },
  });
  keep(callback);
  const me = await fetch(`${base}/api/v1/accounts/me`, { headers: { Cookie: cookie() } });
  if (me.status !== 200) throw new Error(`the admin is not signed in: ${me.status}`);
  return (await me.json()).id;
}

const SIGN_IN_BUTTON =
  "//section[@aria-label='Sign-in options']//button[starts-with(normalize-space(.), 'Continue with')]";
const FILES_REGION = "//*[@role='region' and @aria-label='Files']";

async function signedInSession(run) {
  const { base, idp } = stackUrls();
  const invite = await inviteForBob(base, idp);
  return withSession(async (s) => {
    await s.go(`${base}/invite#${invite}`);
    await s.click(await s.find(SIGN_IN_BUTTON));
    await waitFor(
      async () => new URL(await s.url()).pathname === '/',
      'the files page after the sign-in',
    );
    await s.find(FILES_REGION);
    return run(s, base);
  });
}

/** AC-1 on Safari: sign in by invite through the mock provider, then a folder made by the page is in the root listing. */
async function smoke() {
  return signedInSession(async (s) => {
    const name = `safari-smoke-${Date.now()}`;
    const made = await s.run(
      `const [name, done] = arguments;
       fetch('/api/v1/nodes/root').then((r) => r.json())
         .then((root) => fetch('/api/v1/nodes', { method: 'POST', headers: { 'Content-Type': 'application/json' },
           body: JSON.stringify({ parent_id: root.node_id, name }) }))
         .then((r) => done(r.status), (e) => done(String(e)));`,
      name,
    );
    if (made !== 201) throw new Error(`the folder was not made: ${made}`);
    await s.go(`${new URL(await s.url()).origin}/`);
    await s.find(`${FILES_REGION}//*[normalize-space(.)='${name}']`);
  });
}

/** AC-3 on Safari: the physical footprint of Safari's web content processes around a 64 MiB allocation (weak). */
async function heapSeries() {
  return signedInSession(async (s) => {
    const series = [];
    const sample = (phase) =>
      series.push({
        phase,
        atMs: Date.now(),
        bytes: webContentFootprint(),
        source: 'vmmap footprint (weak)',
      });
    sample('baseline');
    await pause(HEAP_INTERVAL_MS);
    await s.run(
      `globalThis.__heapProbe = new Array(${HEAP_BYTES / 8}).fill(1.5); arguments[0](true);`,
    );
    for (let i = 0; i < 2; i += 1) {
      await pause(HEAP_INTERVAL_MS);
      sample('held');
    }
    await s.run('globalThis.__heapProbe = null; arguments[0](true);');
    for (let i = 0; i < 3; i += 1) {
      await pause(HEAP_INTERVAL_MS);
      sample('released');
    }
    writeFileSync(
      join(resultsDir, 'safari-heap.json'),
      JSON.stringify({ label: 'weak evidence', series }, null, 2),
    );
    const base = series[0].bytes;
    const peak = Math.max(...series.map((x) => x.bytes));
    if (peak - base < 64e6)
      throw new Error(
        `the footprint rose by ${peak - base} bytes, less than 64 MB (weak evidence)`,
      );
    // "and falls back" (AC-3): the lowest released sample within 16 MiB of the baseline. Safari offers no forced
    // collection to a WebDriver client, so this waits on its own collector for the three released samples.
    const released = Math.min(...series.filter((x) => x.phase === 'released').map((x) => x.bytes));
    if (released - base > HEAP_BACK_MAX)
      throw new Error(
        `the footprint stayed ${released - base} bytes above the baseline after the release (weak evidence)`,
      );
    return series;
  });
}

function webContentFootprint() {
  const pids = spawnSync('/usr/bin/pgrep', ['-f', 'com.apple.WebKit.WebContent'], {
    encoding: 'utf8',
  })
    .stdout.split('\n')
    .filter(Boolean);
  let total = 0;
  for (const pid of pids) {
    const out = spawnSync('/usr/bin/vmmap', ['--summary', pid], { encoding: 'utf8' }).stdout;
    const match = /Physical footprint:\s+([\d.]+)([KMG])/.exec(out);
    if (match) total += Number(match[1]) * { K: 1024, M: 1024 ** 2, G: 1024 ** 3 }[match[2]];
  }
  return total;
}

process.exitCode = await main();
