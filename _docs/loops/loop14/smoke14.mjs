// Loop 14 smoke: a second container on this machine lends disk space to a real server.
// Env: WEB, ORIGIN, ISSUER, TOKEN (first-run setup token), CLI (runs `sunnycloud`), PACKAGE (the unpacked setup file),
// LENT (the empty folder to lend), BLOBS (the server's blob folder), WORK (a scratch folder), SHOTS.
import { execFileSync } from 'node:child_process';
import { createHash, randomBytes } from 'node:crypto';
import { readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
const { chromium } = createRequire(process.env.WEB + '/package.json')('@playwright/test');
const { ORIGIN, ISSUER, TOKEN, PACKAGE, LENT, BLOBS, WORK, SHOTS } = process.env;
const TOTAL = 9;
const COPY_WAIT = 300_000;
let n = 0;
let passed = 0;
const check = (title, good, seen) => {
  n += 1;
  passed += good ? 1 : 0;
  console.log(`[${n}/${TOTAL}] ${good ? 'PASS' : 'FAIL'} ${title}: ${seen}`);
};
const walk = (folder) =>
  readdirSync(folder, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory() ? walk(`${folder}/${entry.name}`) : [`${folder}/${entry.name}`],
  );
const sha = (bytes) => createHash('sha256').update(bytes).digest('hex');
const machine = (...args) =>
  execFileSync(`${PACKAGE}/storage-machine.sh`, args.slice(1), { input: args[0], encoding: 'utf8', timeout: 100_000, stdio: ['pipe', 'pipe', 'pipe'] });
const copies = () => walk(`${LENT}/files`).filter((path) => !path.endsWith('.sum'));

await fetch(`${ISSUER}/__control/user`, { method: 'POST', body: '{"user":"alice"}' });
const browser = await chromium.launch();
const context = await browser.newContext({ viewport: { width: 1300, height: 1000 }, ignoreHTTPSErrors: true });
const page = await context.newPage();
page.setDefaultTimeout(20_000);
// Another program that makes a Docker network on this computer makes the browser drop a page load.
const go = async (url) => {
  for (let tries = 0; ; tries += 1) {
    try {
      return await page.goto(url);
    } catch (error) {
      if (tries > 5 || !error.message.includes('ERR_NETWORK_CHANGED')) throw error;
    }
  }
};
const errors = [];
page.on('pageerror', (error) => errors.push(error.message));
try {
  const start = await page.request.post(`${ORIGIN}/api/v1/auth/login-attempts`, {
    headers: { Origin: ORIGIN },
    data: { provider: 'oidc', return_to: '/', client_kind: 'web', setup_token: TOKEN },
  });
  await go((await start.json()).authorization_url);
  const marker = 'SMOKE14 the family photos';
  const bytes = Buffer.concat([Buffer.from(marker), randomBytes(9 * 1024 * 1024)]);
  writeFileSync(`${WORK}/holiday.bin`, bytes);
  writeFileSync(`${WORK}/note.txt`, marker);
  await page.locator('input[type="file"]').first().setInputFiles([`${WORK}/holiday.bin`, `${WORK}/note.txt`]);
  const root = (await (await page.request.get(`${ORIGIN}/api/v1/nodes/root`)).json()).node_id;
  const stored = async () => (await (await page.request.get(`${ORIGIN}/api/v1/nodes/${root}/children`)).json()).items;
  for (let tries = 0; (await stored()).length < 2; tries += 1) {
    if (tries > 60) throw new Error('the two files did not arrive');
    await page.waitForTimeout(500);
  }
  const holiday = (await stored()).find((node) => node.name === 'holiday.bin');
  const content = `${ORIGIN}/api/v1/nodes/${holiday.node_id}/content`;

  await go(`${ORIGIN}/account`);
  await page.getByLabel('Computer name').fill('Living room NAS');
  await page.getByRole('button', { name: 'Add computer' }).click();
  const code = (await page.getByTestId('lend-join-code').textContent()).trim();
  const command = await page.getByTestId('lend-command').textContent();
  await page.screenshot({ path: `${SHOTS}/1-code.png` });
  check('the Account page shows a code once and the command for this server', code.length > 20 && command.includes(ORIGIN) && !command.includes(code), command.trim());

  machine(`${code}\n`, 'join', '--folder', LENT, '--limit', '5GiB', '--keep-free', '1GiB', '--server', ORIGIN);
  const row = page.getByRole('list', { name: 'Computers you lend' });
  await row.getByText('Living room NAS').waitFor();
  check('the setup script joins with the code and leaves no code behind', !readdirSync(LENT).includes('join-code'), readdirSync(LENT).join(' '));

  await row.getByText(/copies: 2 of 2 checked/).waitFor({ timeout: COPY_WAIT });
  await page.screenshot({ path: `${SHOTS}/2-copies.png` });
  check('both files are copied and checked, and the open page says so by itself', copies().length === 2, `${copies().length} files`);

  const readable = walk(LENT).filter((path) => readFileSync(path).includes(marker) || path.includes('holiday'));
  check('nothing on the lent disk is readable or named', readable.length === 0, `${walk(LENT).length} files looked at`);

  const big = walk(BLOBS).sort((a, b) => statSync(b).size - statSync(a).size)[0];
  const whole = readFileSync(big);
  const damaged = Buffer.from(whole);
  damaged[5_000_000] ^= 1;
  writeFileSync(big, damaged);
  const broken = await page.request.get(content).then((r) => r.body()).then(sha, () => 'refused');
  check('the damaged file is not handed out as whole', broken !== sha(bytes), broken.slice(0, 12));

  const until = Date.now() + COPY_WAIT;
  while (Date.now() < until && !readFileSync(big).equals(whole)) await page.waitForTimeout(2_000);
  const again = await page.request.get(content);
  check('the lent computer gave it back, and it downloads whole', sha(await again.body()) === sha(bytes), `HTTP ${again.status()}`);

  await page.getByRole('navigation', { name: 'Admin' }).getByRole('link', { name: 'Lent computers' }).click();
  await page.getByRole('table', { name: 'Lent computers' }).getByText('Living room NAS').waitFor();
  await page.screenshot({ path: `${SHOTS}/3-admin.png` });
  check('the administrator sees the computer and who may lend', await page.getByRole('heading', { name: 'Who may lend a computer' }).isVisible(), 'shown');

  await page.getByRole('button', { name: 'Remove Living room NAS' }).click();
  await page.getByRole('button', { name: 'Remove computer' }).click();
  await page.getByRole('table', { name: 'Lent computers' }).waitFor({ state: 'detached', timeout: 150_000 });
  const status = execFileSync(`${PACKAGE}/storage-machine.sh`, ['status', LENT], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
  check('after the removal it erased everything, and the row left the open page', copies().length === 0 && !readdirSync(LENT).includes('token'), status.split('\n').slice(-2)[0].slice(0, 160));

  const signedOut = await (await browser.newContext({ ignoreHTTPSErrors: true })).request.get(`${ORIGIN}/api/v1/storage-machines`);
  check('nobody signed out reads the list, and the pages raised no error', signedOut.status() === 401 && errors.length === 0, `${signedOut.status()}, errors ${errors.length}`);
} catch (error) {
  await page.screenshot({ path: `${SHOTS}/failed.png` });
  console.log('FAIL', error.message, error.stderr ?? '');
}
console.log(`${passed}/${TOTAL} steps passed`);
await browser.close();
process.exit(passed === TOTAL ? 0 : 1);
