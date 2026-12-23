// Loop 8 smoke: the sign-in provider is called Google when its issuer is Google's, and keeps the generic name otherwise.
// Env: WEB (a folder with @playwright/test), ORIGIN, ISSUER (the mock provider), TOKEN (first-run setup token), STATE (a
// file that keeps the session between the two runs), SHOTS. Run `before` with the mock issuer, then set
// SUNNYCLOUD_OIDC_ISSUER=https://accounts.google.com, restart the api and run `after`.
import { createRequire } from 'node:module';
const { chromium } = createRequire(process.env.WEB + '/package.json')('@playwright/test');
const { ORIGIN, ISSUER, TOKEN, STATE, SHOTS } = process.env;
const after = process.argv[2] === 'after';
const name = after ? 'Google' : 'OpenID Connect';
const other = after ? 'OpenID Connect' : 'Google';
let failed = 0;
const check = (title, good) => { if (!good) failed += 1; console.log(`${good ? 'PASS' : 'FAIL'} ${process.argv[2]}: ${title}`); };

const browser = await chromium.launch();
try {
  const context = await browser.newContext(after ? { storageState: STATE } : {});
  const page = await context.newPage();
  page.setDefaultTimeout(20_000);
  const errors = [];
  page.on('pageerror', (error) => errors.push(String(error)));
  if (!after) {
    await fetch(`${ISSUER}/__control/user`, { method: 'POST', body: JSON.stringify({ user: 'alice' }) });
    const start = await page.request.post(`${ORIGIN}/api/v1/auth/login-attempts`, {
      headers: { Origin: ORIGIN },
      data: { provider: 'oidc', return_to: '/', client_kind: 'web', setup_token: TOKEN },
    });
    await page.goto((await start.json()).authorization_url);
    await page.waitForURL(`${ORIGIN}/**`);
    await context.storageState({ path: STATE });
  }
  await page.goto(`${ORIGIN}/account`);
  await page.getByText(name).first().waitFor();
  const text = await page.locator('body').innerText();
  check(`the Account page says ${name}, not ${other}`, text.includes(name) && !text.includes(other));
  await page.screenshot({ path: `${SHOTS}/account-${process.argv[2]}.png` });

  const guest = await (await browser.newContext()).newPage();
  await guest.goto(ORIGIN);
  const button = guest.getByRole('button', { name: new RegExp(name) });
  await button.waitFor();
  check(`the sign-in page offers ${name}`, (await button.count()) === 1 && !(await guest.locator('body').innerText()).includes(other));
  await guest.screenshot({ path: `${SHOTS}/sign-in-${process.argv[2]}.png` });
  if (after) {
    await button.click();
    await guest.waitForURL(/accounts\.google\.com/);
    check('the button leads to the page of Google', true);
  }
  check('no page raised an error', errors.length === 0);
} finally {
  await browser.close();
}
process.exit(failed ? 1 : 0);
