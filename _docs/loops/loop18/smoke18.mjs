// Loop 18 smoke: files leave a full main disk for the computers of two people, open from there, and come back.
// Env: WEB, ORIGIN, ISSUER, TOKEN (first-run setup token), CLI (runs `sunnycloud`), PACKAGE (the unpacked setup file),
// LENT (an empty folder; one sub folder per computer), BLOBS (the server's blob folder), DB (database container), WORK, SHOTS.
import { execFileSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { mkdirSync, readdirSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
const { chromium } = createRequire(process.env.WEB + '/package.json')('@playwright/test');
const { ORIGIN, ISSUER, TOKEN, CLI, PACKAGE, LENT, BLOBS, DB, WORK, SHOTS } = process.env;
const TOTAL = 12;
const MIB = 1024 * 1024;
const WAIT = 400_000;
let n = 0;
let passed = 0;
const check = (title, good, seen) => {
  n += 1;
  passed += good ? 1 : 0;
  console.log(`[${n}/${TOTAL}] ${good ? 'PASS' : 'FAIL'} ${title}: ${seen}`);
};
const run = (file, args, more = {}) =>
  execFileSync(file, args, { encoding: 'utf8', timeout: 100_000, stdio: ['pipe', 'pipe', 'pipe'], input: '', ...more });
const walk = (folder) =>
  readdirSync(folder, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory() ? walk(`${folder}/${entry.name}`) : [entry.name],
  );
const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');
const sql = (text) => run('docker', ['exec', '-i', DB, 'psql', '-U', 'postgres', '-d', 'acceptance', '-Atc', text]).trim();
const project = (who) => ({ env: { ...process.env, COMPOSE_PROJECT_NAME: `smoke18-${who}` } });
const machine = (who, input, ...args) => run(`${PACKAGE}/storage-machine.sh`, args, { input, ...project(who) });
const power = (who, what) =>
  run('docker', ['compose', '--project-directory', `${LENT}/${who}/setup`, '-f', `${LENT}/${who}/setup/compose.yml`, what], project(who));
const copies = (who) => walk(`${LENT}/${who}/files`).filter((name) => !name.endsWith('.sum'));
const user = (name) => fetch(`${ISSUER}/__control/user`, { method: 'POST', body: JSON.stringify({ user: name }) });
const token = (...args) => JSON.parse(run(CLI, ['--json', 'admin', ...args])).data.token;
const until = async (title, test, wait = WAIT) => {
  for (const end = Date.now() + wait; Date.now() < end; ) {
    if (await test()) return;
    await new Promise((done) => setTimeout(done, 1_000));
  }
  throw new Error(`waited too long: ${title}`);
};

const browser = await chromium.launch();
const errors = [];
const head = { Origin: ORIGIN };
const signIn = async (who, extra) => {
  await user(who);
  const page = await (await browser.newContext({ viewport: { width: 1300, height: 1000 }, ignoreHTTPSErrors: true })).newPage();
  page.setDefaultTimeout(20_000);
  page.on('pageerror', (error) => errors.push(error.message));
  const start = await page.request.post(`${ORIGIN}/api/v1/auth/login-attempts`, {
    headers: head,
    data: { provider: 'oidc', return_to: '/', client_kind: 'web', ...extra },
  });
  await go(page, (await start.json()).authorization_url);
  return page;
};
// Another program that makes a Docker network on this computer makes the browser drop a page load.
const go = async (page, url) => {
  for (let tries = 0; ; tries += 1) {
    try {
      return await page.goto(url);
    } catch (error) {
      if (tries > 5 || !error.message.includes('ERR_NETWORK_CHANGED')) throw error;
    }
  }
};
const get = async (page, path) => (await page.request.get(`${ORIGIN}/api/v1${path}`)).json();
const lend = async (page, who) => {
  mkdirSync(`${LENT}/${who}`);
  await go(page, `${ORIGIN}/account`);
  await page.getByLabel('Computer name').fill(`Computer of ${who}`);
  await page.getByRole('button', { name: 'Add computer' }).click();
  const code = (await page.getByTestId('lend-join-code').textContent()).trim();
  machine(who, `${code}\n`, 'join', '--folder', `${LENT}/${who}`, '--limit', '5GiB', '--keep-free', '1GiB', '--server', ORIGIN);
};
const limit = async (bytes) => {
  const answer = await alice.request.put(`${ORIGIN}/api/v1/admin/space-limits/main`, { headers: head, data: { limit: bytes } });
  if (answer.status() !== 204) throw new Error(`space limit: ${answer.status()} ${await answer.text()}`);
};

let alice;
try {
  alice = await signIn('alice', { setup_token: TOKEN });
  const me = await get(alice, '/accounts/me');
  const bob = await signIn('bob', { invite_token: token('invite', '--admin', me.id, 'create') });
  await lend(alice, 'alice');
  await lend(bob, 'bob');

  const film = randomBytes(60 * MIB);
  const recent = randomBytes(20 * MIB);
  writeFileSync(`${WORK}/film.bin`, film);
  writeFileSync(`${WORK}/recent.bin`, recent);
  await go(alice, `${ORIGIN}/`);
  await alice.locator('input[type="file"]').first().setInputFiles([`${WORK}/film.bin`, `${WORK}/recent.bin`]);
  const nodes = async () => (await get(alice, `/nodes/${me.root_node_id}/children`)).items;
  await until('the upload', async () => (await nodes()).length === 2);
  const id = Object.fromEntries((await nodes()).map((node) => [node.name, node.node_id]));
  const content = `${ORIGIN}/api/v1/nodes/${id['film.bin']}/content`;
  await until('the copies', () => sql('SELECT count(*) FROM storage_copies WHERE proven_at IS NOT NULL') === '4');
  check('computers of two people hold proven copies of both files', copies('alice').length === 2 && copies('bob').length === 2, 'two each');

  const blob = sql('SELECT id FROM blobs ORDER BY size DESC LIMIT 1');
  const onServer = () => walk(BLOBS).some((name) => name.includes(blob) || name.includes(blob.replaceAll('-', '')));
  const there = onServer();
  sql(`UPDATE blobs SET created_at = created_at - interval '31 days' WHERE id = '${blob}'`);
  await limit(85 * MIB);
  await until('the old file leaves', () => sql(`SELECT moved_out_at IS NOT NULL FROM blobs WHERE id = '${blob}'`) === 't');
  await until('the deletion on the server', () => !onServer(), 30_000);
  const moved = sql('SELECT count(*) FROM blobs WHERE moved_out_at IS NOT NULL');
  check('with the disk nearly full the large old file leaves, the recent one stays', there && moved === '1', `${moved} moved`);

  const started = Date.now();
  const first = await alice.request.get(content, { headers: { Range: 'bytes=0-1023' } });
  const opened = Date.now() - started;
  const middle = await alice.request.get(content, { headers: { Range: 'bytes=40000000-40999999' } });
  check(
    'a piece from the middle comes at once from a lent computer',
    middle.status() === 206 && (await middle.body()).equals(film.subarray(40_000_000, 41_000_000)) && first.status() === 206,
    `first bytes after ${opened} ms`,
  );
  const wholeAt = Date.now();
  const whole = await (await alice.request.get(content)).body();
  check('the whole file downloads unchanged', sha(whole) === sha(film), `60 MiB in ${Date.now() - wholeAt} ms`);

  power('alice', 'stop');
  const one = await (await alice.request.get(content)).body();
  check('with one computer off it still downloads', sha(one) === sha(film), 'same SHA-256');

  power('bob', 'stop');
  const none = await alice.request.get(content);
  const reason = await none.json();
  check('with both off the answer says so and is not an error of the server', none.status() === 404 && reason.reason === 'holders_offline', JSON.stringify(reason));
  await go(alice, `${ORIGIN}/`);
  await alice.getByText('film.bin').first().dblclick();
  await alice.getByRole('dialog').getByRole('link', { name: 'Download' }).first().click();
  await alice.getByText(/family computers that are off/).first().waitFor();
  await alice.screenshot({ path: `${SHOTS}/1-off.png` });
  const kept = sql(`SELECT count(*) FROM storage_copies WHERE blob_id = '${blob}' AND proven_at IS NOT NULL`);
  check('the page says where the file is, and both copies still count', kept === '2', `${kept} copies`);

  power('alice', 'start');
  power('bob', 'start');
  await until('the computers come back', async () => (await alice.request.get(content)).status() === 200, 90_000);
  check('back on, it opens again', sha(await (await alice.request.get(content)).body()) === sha(film), 'same SHA-256');

  // A computer counts for the shared space after a day in which it was on.
  const before = (await get(alice, '/accounts/me/quota')).shared_free;
  sql(
    "UPDATE storage_machines SET joined_at = joined_at - interval '30 hours'; INSERT INTO storage_machine_hours (machine_id, hour) " +
      'SELECT m.id, floor(extract(epoch FROM clock_timestamp()) / 3600)::bigint - h FROM storage_machines m, generate_series(1, 31) h ON CONFLICT DO NOTHING',
  );
  const pool = await get(alice, '/admin/storage-machines');
  const after = (await get(alice, '/accounts/me/quota')).shared_free;
  await go(alice, `${ORIGIN}/admin?tab=lent`);
  await alice.getByRole('navigation', { name: 'Admin' }).getByRole('link', { name: 'Lent computers' }).click();
  await alice.getByText(/lie only on them/).waitFor();
  await alice.screenshot({ path: `${SHOTS}/2-pool.png` });
  check('both computers make the shared space larger, and the page says what lies only there', after - before > 4 * 1024 * MIB && pool.moved_files === 1, `${before} -> ${after}`);

  await alice.getByRole('button', { name: 'Remove Computer of bob' }).click();
  await alice.getByRole('button', { name: 'Remove computer', exact: true }).click();
  await limit(500 * MIB);
  await until('the file comes back', () => sql(`SELECT moved_out_at IS NULL FROM blobs WHERE id = '${blob}'`) === 't' && onServer());
  check('a removed computer gives the file back first', sha(await (await alice.request.get(content)).body()) === sha(film), 'on the server again');
  await until('the erasing', () => copies('bob').length === 0 && !readdirSync(`${LENT}/bob`).includes('token'));
  check('then it erases everything', true, 'no copy, no token');

  const audit = sql("SELECT count(*) FROM blobs WHERE state <> 'committed' OR moved_out_at IS NOT NULL");
  check('nothing is marked damaged or moved, and no page raised an error', audit === '0' && errors.length === 0, `errors ${errors.length} ${errors.join('; ')}`);
} catch (error) {
  await alice?.screenshot({ path: `${SHOTS}/failed.png` });
  console.log('FAIL', error.message, error.stderr ?? '');
}
console.log(`${passed}/${TOTAL} steps passed`);
await browser.close();
process.exit(passed === TOTAL ? 0 : 1);
