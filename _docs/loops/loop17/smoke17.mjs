// Loop 17 smoke: two people, real browsers, a real server with the vault. Env: WEB, ORIGIN, ISSUER, TOKEN (first-run
// setup token), WORK (a scratch folder), SHOTS.
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium } = createRequire(process.env.WEB + "/package.json")(
  "@playwright/test",
);
const { ORIGIN, ISSUER, TOKEN, WORK, SHOTS } = process.env;
const PRIVATE = "copper willow stanza orbit thimble";
const FAMILY = "velvet anchor puzzle meadow lantern";
const CHANGED = "harbor quilt magnet saffron ledger";
const TOTAL = 10;
let n = 0;
let passed = 0;
const check = (title, good, seen) => {
  n += 1;
  passed += good ? 1 : 0;
  console.log(`[${n}/${TOTAL}] ${good ? "PASS" : "FAIL"} ${title}: ${seen}`);
};
const browser = await chromium.launch();
const errors = [];
const shown = (locator) =>
  locator.waitFor({ timeout: 20_000 }).then(
    () => true,
    () => false,
  );
const path = (page) => new URL(page.url()).pathname;
// Another program that makes a Docker network on this computer makes the browser drop a page load.
async function go(page, url) {
  for (let tries = 0; ; tries += 1) {
    try {
      return await page.goto(url.startsWith("http") ? url : ORIGIN + url);
    } catch (error) {
      if (tries > 5 || !error.message.includes("ERR_NETWORK_CHANGED"))
        throw error;
    }
  }
}
async function person(user, extra, state) {
  const context = await browser.newContext({
    viewport: { width: 1300, height: 900 },
    storageState: state,
  });
  const page = await context.newPage();
  page.setDefaultTimeout(20_000);
  page.on("pageerror", (error) => errors.push(error.message));
  if (user) {
    await fetch(`${ISSUER}/__control/user`, {
      method: "POST",
      body: JSON.stringify({ user }),
    });
    const start = await page.request.post(
      `${ORIGIN}/api/v1/auth/login-attempts`,
      {
        headers: { Origin: ORIGIN },
        data: {
          provider: "oidc",
          return_to: "/",
          client_kind: "web",
          ...extra,
        },
      },
    );
    const answer = await start.json();
    if (!answer.authorization_url)
      throw new Error(`sign-in of ${user}: ${JSON.stringify(answer)}`);
    await go(page, answer.authorization_url);
    await page.waitForURL(`${ORIGIN}/`);
  }
  return page;
}
const press = (page, name) =>
  page.getByRole("button", { name, exact: true }).click();
async function make(page, passphrase, name) {
  await go(page, "/vaults");
  await press(page, "New vault");
  await page.getByText("My own").click();
  await page.getByLabel("Name of the vault").fill(name);
  await page.getByLabel("Passphrase", { exact: true }).fill(passphrase);
  await page.getByLabel("Passphrase again").fill(passphrase);
  await press(page, "Create the vault");
  await page.getByLabel("I have saved the recovery key").check();
  await press(page, "Open the vault");
  await page.getByRole("button", { name: "Add files" }).waitFor();
  return path(page);
}
async function unlock(page, passphrase) {
  await page.getByLabel("Passphrase", { exact: true }).fill(passphrase);
  await press(page, "Open");
}
async function add(page, name, text) {
  writeFileSync(`${WORK}/${name}`, text);
  // A person cannot press the button before the folder is read.
  await page.locator("button:enabled", { hasText: "Add files" }).waitFor();
  await page.locator("[data-vault-picker]").setInputFiles(`${WORK}/${name}`);
  await page.getByRole("button", { name, exact: true }).waitFor();
}
try {
  const owner = await person("alice", { setup_token: TOKEN });
  const one = await make(owner, PRIVATE, "Private");
  await add(owner, "will.txt", "SMOKE17 private");
  const two = await make(owner, FAMILY, "Family");
  await add(owner, "tickets.txt", "SMOKE17 family");
  const { items } = await (
    await owner.request.get(`${ORIGIN}/api/v1/vaults`)
  ).json();
  check(
    "two vaults, each at the address with its own id",
    one === `/vaults/${items[0]?.id}` && two === `/vaults/${items[1]?.id}`,
    `${one} ${two}`,
  );

  await owner.getByRole("link", { name: "Vaults", exact: true }).last().click();
  const rows = owner
    .getByRole("list", { name: "Your vaults" })
    .getByRole("listitem");
  await rows.nth(1).waitFor();
  await owner.screenshot({ path: `${SHOTS}/list.png` });
  check(
    "/vaults lists both",
    path(owner) === "/vaults" && (await rows.count()) === 2,
    (await rows.allInnerTexts()).join(" | ").replaceAll("\n", " "),
  );

  await rows.getByRole("link", { name: "Private" }).click();
  const locked = await shown(
    owner.getByRole("heading", { name: "“Private” is locked" }),
  );
  await unlock(owner, FAMILY);
  const refused = await shown(
    owner.getByText("This passphrase does not open the vault."),
  );
  await unlock(owner, PRIVATE);
  const mine = await shown(
    owner.getByRole("button", { name: "will.txt", exact: true }),
  );
  const others = await owner
    .getByRole("button", { name: "tickets.txt", exact: true })
    .count();
  check(
    "a vault that was left is locked, and only its own passphrase opens it",
    locked && refused && mine && others === 0,
    `locked ${locked}, other passphrase refused ${refused}, own file ${mine}`,
  );

  const invite = await owner.request.post(`${ORIGIN}/api/v1/admin/invites`, {
    headers: { Origin: ORIGIN },
    data: { note: "smoke" },
  });
  const invited = await invite.json();
  const member = await person("bob", { invite_token: invited.token });
  await go(owner, "/vaults");
  await owner.getByRole("button", { name: "Share Family" }).click();
  const dialog = owner.getByRole("dialog", { name: "Share Family" });
  await dialog
    .getByRole("button", { name: /^Share with/ })
    .first()
    .click();
  await owner.waitForTimeout(1000);
  await owner.screenshot({ path: `${SHOTS}/share.png` });
  const members = await (
    await owner.request.get(
      `${ORIGIN}/api/v1/nodes/${items[1].root_node_id}/members`,
    )
  ).json();
  check(
    "the second vault is shared from the Vaults page",
    members.items?.length === 1,
    `${members.items?.length} person`,
  );

  await go(member, "/vaults");
  const theirs = member
    .getByRole("list", { name: "Shared with you" })
    .getByRole("listitem");
  await theirs.first().waitFor();
  await member.screenshot({ path: `${SHOTS}/member.png` });
  const names = (await theirs.allInnerTexts())
    .join(" | ")
    .replaceAll("\n", " ");
  check(
    "the other person sees that vault only",
    (await theirs.count()) === 1 && names.includes("Family"),
    names,
  );
  await theirs.getByRole("link").click();
  await unlock(member, FAMILY);
  const opened = await shown(
    member.getByRole("button", { name: "tickets.txt", exact: true }),
  );
  const direct = await member.request.get(
    `${ORIGIN}/api/v1/vaults/${items[0].id}`,
  );
  await go(member, one);
  const missing = await shown(
    member.getByText("You have no vault at this address."),
  );
  check(
    "they open it with its passphrase, and nothing of the private one",
    opened && direct.status() === 404 && missing,
    `opened ${opened}, private header ${direct.status()}, its address says no vault ${missing}`,
  );

  // The owner's second browser knows the first vault only; then meets the second.
  const second = await person(null, null, {
    cookies: await owner.context().cookies(),
    origins: [],
  });
  await go(second, one);
  await unlock(second, PRIVATE);
  await second.getByRole("button", { name: "will.txt", exact: true }).waitFor();
  await go(second, two);
  const met = await shown(
    second.getByRole("heading", { name: "“Family” is locked" }),
  );
  await unlock(second, FAMILY);
  await second
    .getByRole("button", { name: "tickets.txt", exact: true })
    .waitFor();
  await second.reload();
  await second.getByRole("heading", { name: "“Family” is locked" }).waitFor();
  check(
    "a browser that knows other vaults opens a new one without a question",
    met,
    `straight to the passphrase ${met}`,
  );

  // An older copy: the header from before a passphrase change, put in place of the answer.
  const before = await (
    await second.request.get(`${ORIGIN}/api/v1/vaults/${items[1].id}`)
  ).json();
  await unlock(second, FAMILY);
  await press(second, "Change the passphrase");
  await second.getByText("My own").click();
  await second.getByLabel("New passphrase", { exact: true }).fill(CHANGED);
  await second.getByLabel("New passphrase again").fill(CHANGED);
  const put = second.waitForResponse((response) =>
    response.url().endsWith("/header"),
  );
  await press(second, "Change");
  await put;
  await second.route(`**/api/v1/vaults/${items[1].id}`, async (route) => {
    const answer = await route.fetch();
    await route.fulfill({
      response: answer,
      json: { ...(await answer.json()), header: before.header },
    });
  });
  await go(second, two);
  await unlock(second, FAMILY);
  const warned = await shown(
    second.getByRole("heading", {
      name: /^This is not “Family” as you opened it here before/,
    }),
  );
  await second.screenshot({ path: `${SHOTS}/replaced.png` });
  check(
    "an older copy of a vault is refused",
    warned,
    `warning shown ${warned}`,
  );

  await go(owner, "/vault");
  await rows.nth(1).waitFor();
  const old = path(owner);
  await go(owner, `/vaults/${items[0].root_node_id}`);
  await owner.getByRole("heading", { name: "“Private” is locked" }).waitFor();
  check(
    "the old address leads to the list, a folder id to its vault",
    old === "/vaults" && path(owner) === one,
    `${old} ${path(owner)}`,
  );
  check(
    "no page raised an error",
    errors.length === 0,
    errors.join("; ") || "none",
  );
} finally {
  await browser.close();
  console.log(`${passed}/${TOTAL} steps passed`);
}
process.exit(passed === TOTAL ? 0 : 1);
