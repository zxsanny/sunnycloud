// Loop 22 smoke: a disk is lent with the one command of the Account page, typed into a terminal as a person would.
// Env: WEB, ORIGIN (the page), SITE (the same server behind a real Caddy that serves /lend), ISSUER, TOKEN (first-run
// setup token, empty when alice exists), LENT (a folder that does not exist yet), CA (the test certificate, for curl), SHOTS.
import { execFileSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
const { chromium } = createRequire(process.env.WEB + '/package.json')('@playwright/test');
const { ORIGIN, SITE, ISSUER, TOKEN, LENT, CA, SHOTS } = process.env;
const check = (title, good, seen = '') => console.log(`${good ? 'PASS' : 'FAIL'} ${title} ${seen}`);
const env = { ...process.env, CURL_CA_BUNDLE: CA, COMPOSE_PROJECT_NAME: 'smoke22' };
delete env.TOKEN;
/** Runs a command in a terminal of its own (`script`) with the typed answers; returns what the terminal showed. */
const terminal = (command, typed, more = {}) => {
  try {
    return execFileSync('script', ['-qec', command, '/dev/null'], { input: typed, env: { ...env, ...more }, encoding: 'utf8', timeout: 90_000 });
  } catch (error) {
    return `${error.stdout}\nEXIT ${error.status}`;
  }
};

const browser = await chromium.launch();
try {
  const page = await (await browser.newContext({ viewport: { width: 1200, height: 1100 }, ignoreHTTPSErrors: true })).newPage();
  page.setDefaultTimeout(20_000);
  await fetch(`${ISSUER}/__control/user`, { method: 'POST', body: JSON.stringify({ user: 'alice' }) });
  const start = await page.request.post(`${ORIGIN}/api/v1/auth/login-attempts`, {
    headers: { Origin: ORIGIN },
    data: { provider: 'oidc', return_to: '/', client_kind: 'web', ...(TOKEN ? { setup_token: TOKEN } : {}) },
  });
  await page.goto((await start.json()).authorization_url);
  await page.goto(`${ORIGIN}/account`);
  await page.getByLabel('Computer name').fill('Living room');
  await page.getByRole('button', { name: 'Add computer' }).click();
  const shown = (await page.getByTestId('lend-command').textContent()).trim();
  await page.getByTestId('lend-command').scrollIntoViewIfNeeded();
  await page.screenshot({ path: `${SHOTS}/command.png` });
  check('the page shows one command with the code', /^SC_JOIN_CODE='sc_smj_[\w-]+' bash -c /.test(shown));
  const command = shown.replaceAll(ORIGIN, SITE);

  // Refusals come before anything is downloaded, created or the code is used.
  const noDocker = terminal(command, '', { DOCKER_HOST: 'unix:///nowhere.sock' });
  check('no right to use Docker: says what to do', noDocker.includes('usermod -aG docker') && !existsSync(LENT));
  const noCode = terminal(command.replace(/^SC_JOIN_CODE='[^']*' /, ''), '');
  check('a half copied command is refused', noCode.includes('copy the whole command'));

  const joined = terminal(command, `${LENT}\n2\n`);
  console.log(joined.replaceAll(/sc_smj_[\w-]+/g, '<code>').replaceAll('\r', '\n').split('\n').filter((l) => l.trim() && !/^#|%$|\[\+\]|Creating|Starting|Stopping|Created|Network|Container/.test(l.trim())).map((l) => `    | ${l.slice(0, 170)}`).join('\n'));
  check('two answers, then joined', joined.includes('Joined.') && !joined.includes('EXIT'));
  check('the code is on no screen and in no file', !joined.includes('sc_smj_') && !existsSync(`${LENT}/join-code`));
  await page.getByText(/Living room/).first().waitFor();
  await page.getByText(/Getting copies|Keeping copies|Ready|2\.\d GB|GiB/).first().waitFor();
  const row = await page.getByRole('list', { name: 'Computers you lend' }).innerText();
  check('the page shows it joined', /Living room[^R]*Up to date/.test(row), row.replaceAll('\n', ' / '));
  await page.screenshot({ path: `${SHOTS}/joined.png` });
  const status = terminal(`${LENT}/setup/storage-machine.sh status ${LENT}`, '');
  check('the script in the lent folder answers later', /Up|running/.test(status) && !status.includes('EXIT'));
  const again = terminal(command, `${LENT}-2\n2\n`, { COMPOSE_PROJECT_NAME: 'smoke22b' });
  check('the code works once, refused at once', again.includes('refused the join code') && again.includes('EXIT 1'), again.slice(-160).trim());
} finally {
  await browser.close();
}
