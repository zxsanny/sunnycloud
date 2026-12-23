// Loop 26 smoke: the open vault works like a folder; two people, a real server with the vault. Env: WEB, ORIGIN, ISSUER, TOKEN (first-run
// setup token), WORK (a scratch folder), SHOTS.
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium } = createRequire(process.env.WEB + "/package.json")(
  "@playwright/test",
);
const { ORIGIN, ISSUER, TOKEN, WORK, SHOTS } = process.env;
const PHRASE = "copper willow stanza orbit thimble";
const TOTAL = 11;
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
async function person(user, extra, state, device = {}) {
  const context = await browser.newContext({
    viewport: { width: 1300, height: 900 },
    storageState: state,
    ...device,
  });
  // No save dialog in a headless browser: the page then hands the file over as a download.
  await context.addInitScript(() => delete window.showSaveFilePicker);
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
const row = (page, name) => page.getByRole("row", { name, exact: true });
const picked = (page) =>
  page
    .locator('[data-entry][aria-selected="true"]')
    .evaluateAll((rows) =>
      rows.map((r) => r.getAttribute("aria-label")).join(),
    );
async function unlock(page, passphrase) {
  await page.getByLabel("Passphrase", { exact: true }).fill(passphrase);
  await press(page, "Open");
}
async function add(page, name, text) {
  writeFileSync(`${WORK}/${name}`, text);
  // A person cannot press the button before the folder is read.
  await page.locator("button:enabled", { hasText: "Add files" }).waitFor();
  await page.locator("[data-vault-picker]").setInputFiles(`${WORK}/${name}`);
  await row(page, name).waitFor();
}
try {
  const owner = await person("alice", { setup_token: TOKEN });
  const top = await make(owner, PHRASE, "Family");
  for (const name of ["a.txt", "b.txt", "c.txt", "d.txt"])
    await add(owner, name, `SMOKE26 ${name}`);
  await press(owner, "New folder");
  await owner.getByRole("dialog").getByRole("textbox").fill("Papers");
  await press(owner, "Create");
  await row(owner, "Papers").waitFor();
  let saved = 0;
  owner.on("download", () => (saved += 1));

  await row(owner, "a.txt").click();
  const one = await picked(owner);
  await row(owner, "Papers").click();
  const folder = await picked(owner);
  await owner.waitForTimeout(700);
  check(
    "a click selects and opens nothing",
    one === "a.txt" &&
      folder === "Papers" &&
      path(owner) === top &&
      saved === 0,
    `${one}; ${folder}; downloads ${saved}`,
  );

  await row(owner, "a.txt").click();
  await row(owner, "c.txt").click({ modifiers: ["Control"] });
  const ctrl = await picked(owner);
  check("Ctrl+click adds one", ctrl === "a.txt,c.txt", ctrl);
  await row(owner, "a.txt").click();
  await row(owner, "d.txt").click({ modifiers: ["Shift"] });
  const range = await picked(owner);
  await owner.screenshot({ path: `${SHOTS}/selected.png` });
  check(
    "Shift+click selects the range",
    range === "a.txt,b.txt,c.txt,d.txt",
    range,
  );

  await row(owner, "a.txt").click();
  await owner.keyboard.press("ArrowDown");
  await owner.keyboard.press("Shift+ArrowDown");
  const keys = await picked(owner);
  check("the arrow keys move and extend", keys === "b.txt,c.txt", keys);

  const [file] = await Promise.all([
    owner.waitForEvent("download"),
    row(owner, "b.txt").dblclick(),
  ]);
  const text = readFileSync(await file.path(), "utf8");
  check(
    "a double click downloads a file, decrypted",
    file.suggestedFilename() === "b.txt" && text === "SMOKE26 b.txt",
    `${file.suggestedFilename()}: ${text}`,
  );

  await row(owner, "a.txt").click();
  await row(owner, "b.txt").click({ modifiers: ["Shift"] });
  await press(owner, "Move to…");
  const dialog = owner.getByRole("dialog", { name: "Move 2 items" });
  await dialog.getByRole("button", { name: "Papers" }).click();
  await dialog.getByRole("button", { name: "Move here" }).click();
  await row(owner, "b.txt").waitFor({ state: "detached" });
  await row(owner, "Papers").dblclick();
  await row(owner, "b.txt").waitFor();
  const inside = await picked(owner);
  check(
    "two files move together; a double click enters the folder, nothing selected there",
    path(owner).startsWith(`${top}/`) &&
      (await row(owner, "a.txt").count()) === 1 &&
      inside === "",
    `${path(owner) === top ? "still outside" : "inside"}, selected "${inside}"`,
  );

  await row(owner, "a.txt").click();
  await row(owner, "b.txt").click({ modifiers: ["Control"] });
  const bar = owner.getByRole("toolbar", { name: "Selected items" });
  await bar.getByRole("button", { name: "Delete" }).click();
  const asked = await bar.innerText();
  await bar.getByRole("button", { name: "Delete" }).click();
  const gone = await shown(owner.getByText("Nothing here yet"));
  check(
    "two files are deleted together after the ordinary question",
    gone && asked.includes("Delete 2 items?"),
    asked.replaceAll("\n", " "),
  );

  await owner
    .getByRole("navigation", { name: "Breadcrumb" })
    .getByRole("link", { name: "Family" })
    .click();
  await row(owner, "c.txt").waitFor();
  const { items } = await (
    await owner.request.get(`${ORIGIN}/api/v1/vaults`)
  ).json();
  const invite = await owner.request.post(`${ORIGIN}/api/v1/admin/invites`, {
    headers: { Origin: ORIGIN },
    data: { note: "smoke" },
  });
  const viewer = await person("bob", {
    invite_token: (await invite.json()).token,
  });
  await go(owner, "/vaults");
  await owner.getByRole("button", { name: "Share Family" }).click();
  await owner
    .getByRole("dialog", { name: "Share Family" })
    .getByRole("button", { name: /^Share with/ })
    .first()
    .click();
  const members = `${ORIGIN}/api/v1/nodes/${items[0].root_node_id}/members`;
  let role;
  for (let tries = 0; tries < 20 && !role; tries += 1) {
    role = (await (await owner.request.get(members)).json()).items?.[0]?.role;
    if (!role) await owner.waitForTimeout(250);
  }
  await go(viewer, "/vaults");
  await viewer
    .getByRole("list", { name: "Shared with you" })
    .getByRole("link")
    .click();
  await unlock(viewer, PHRASE);
  await row(viewer, "c.txt").click();
  await row(viewer, "d.txt").click({ modifiers: ["Shift"] });
  const seen = await picked(viewer);
  const bars = await viewer
    .getByRole("toolbar", { name: "Selected items" })
    .count();
  check(
    "a person who may only view selects, and gets no Move or Delete",
    role === "viewer" && seen === "c.txt,d.txt" && bars === 0,
    `${role}: ${seen}, bars ${bars}`,
  );

  const phone = await person(
    null,
    null,
    { cookies: await owner.context().cookies(), origins: [] },
    { viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true },
  );
  await go(phone, top);
  await unlock(phone, PHRASE);
  await row(phone, "c.txt").waitFor();
  await phone.screenshot({ path: `${SHOTS}/phone.png` });
  const [tapped] = await Promise.all([
    phone.waitForEvent("download"),
    row(phone, "c.txt").tap(),
  ]);
  check(
    "a tap on a phone opens at once",
    tapped.suggestedFilename() === "c.txt",
    tapped.suggestedFilename(),
  );

  await go(owner, "/");
  await row(owner, "Family").click();
  const outside = path(owner);
  await row(owner, "Family").dblclick();
  await owner.waitForURL(/\/vaults\//);
  check(
    "the Files page is as before: the vault's row opens on a double click",
    outside === "/",
    path(owner),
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
