// Loop 34 smoke: the version history of a file; two people, a real server. Env: WEB, ORIGIN, ISSUER, TOKEN
// (first-run setup token), WORK (a scratch folder), SHOTS.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium } = createRequire(process.env.WEB + "/package.json")(
  "@playwright/test",
);
const { ORIGIN, ISSUER, TOKEN, WORK, SHOTS } = process.env;
const TOTAL = 12;
let n = 0;
let passed = 0;
const check = (title, good, seen) => {
  n += 1;
  passed += good ? 1 : 0;
  console.log(`[${n}/${TOTAL}] ${good ? "PASS" : "FAIL"} ${title}: ${seen}`);
};
const browser = await chromium.launch();
const errors = [];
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
async function person(user, extra) {
  const context = await browser.newContext({
    viewport: { width: 1300, height: 900 },
  });
  // No save dialog in a headless browser: the page then hands the file over as a download.
  await context.addInitScript(() => delete window.showSaveFilePicker);
  const page = await context.newPage();
  page.setDefaultTimeout(20_000);
  page.on("pageerror", (error) => errors.push(error.message));
  await fetch(`${ISSUER}/__control/user`, {
    method: "POST",
    body: JSON.stringify({ user }),
  });
  const start = await page.request.post(
    `${ORIGIN}/api/v1/auth/login-attempts`,
    {
      headers: { Origin: ORIGIN },
      data: { provider: "oidc", return_to: "/", client_kind: "web", ...extra },
    },
  );
  const answer = await start.json();
  if (!answer.authorization_url) throw new Error(`sign-in of ${user} failed`);
  await go(page, answer.authorization_url);
  await page.waitForURL(`${ORIGIN}/`);
  return page;
}
const row = (page, name) => page.getByRole("row", { name, exact: true });
const item = (page, name) => page.getByRole("menuitem", { name, exact: true });
async function saved(page, act) {
  const [file] = await Promise.all([page.waitForEvent("download"), act()]);
  const path = `${WORK}/${file.suggestedFilename()}`;
  await file.saveAs(path);
  return { name: file.suggestedFilename(), path };
}
const text = (page) => page.locator(".cm-content");
const dialog = (page) => page.getByRole("dialog");
const earlier = (page) => page.getByRole("button", { name: /^Restore the version/ });
const links = (page) => page.getByRole("link", { name: /^Download the version/ });
const content = (page, base) =>
  page.request.get(`${ORIGIN}/api/v1/${base}/content`).then((r) => r.text());
/** Opens the file, replaces its text, and closes it: the room saves when the last person leaves. */
async function write(page, name, words) {
  await row(page, name).dblclick();
  await text(page).waitFor();
  await text(page).click();
  await page.keyboard.press("Control+a");
  await page.keyboard.type(words);
  await page.waitForTimeout(500);
  await page.getByRole("button", { name: /^Close/ }).first().click();
  await text(page).waitFor({ state: "detached" });
}
async function until(what, want) {
  let seen;
  for (let tries = 0; tries < 60; tries += 1) {
    seen = await what();
    if (seen === want) return seen;
    await new Promise((done) => setTimeout(done, 250));
  }
  return seen;
}
async function versions(page, name) {
  await row(page, name).click({ button: "right" });
  await item(page, "Version history…").click();
  await page.getByText("Current version").waitFor();
}
const shut = (page) => page.getByRole("button", { name: "Close version history" }).click();
try {
  mkdirSync(WORK, { recursive: true });
  const owner = await person("alice", { setup_token: TOKEN });
  await owner.getByText("This folder is empty").waitFor();
  writeFileSync(`${WORK}/plan.txt`, "first");
  await owner.getByLabel("Choose files to upload").setInputFiles([`${WORK}/plan.txt`]);
  await row(owner, "plan.txt").waitFor();
  const { node_id: root } = await (await owner.request.get(`${ORIGIN}/api/v1/nodes/root`)).json();
  const list = await (await owner.request.get(`${ORIGIN}/api/v1/nodes/${root}/children`)).json();
  const id = list.items[0].node_id;
  const mine = `nodes/${id}`;

  await versions(owner, "plan.txt");
  const none = await owner.getByText("None yet.").isVisible();
  check("a new file has no earlier version", none && (await earlier(owner).count()) === 0, none);
  await shut(owner);

  await write(owner, "plan.txt", "second");
  const changed = await until(() => content(owner, mine), "second");
  await versions(owner, "plan.txt");
  await earlier(owner).first().waitFor();
  check("after an edit the old content is an earlier version", changed === "second" && (await earlier(owner).count()) === 1, changed);
  const old = await saved(owner, () => links(owner).nth(1).click());
  check("it can be downloaded, under the name of the file", old.name === "plan.txt" && readFileSync(old.path, "utf8") === "first", `${old.name}: ${readFileSync(old.path, "utf8")}`);
  await owner.screenshot({ path: `${SHOTS}/versions.png` });

  await earlier(owner).first().click();
  await owner.getByText(/ is back\./).waitFor();
  const back = await content(owner, mine);
  check("Restore brings it back", back === "first", back);
  const other2 = await saved(owner, () => links(owner).nth(1).click());
  check("what it replaced is in the list now", readFileSync(other2.path, "utf8") === "second", readFileSync(other2.path, "utf8"));
  await shut(owner);

  const invite = await owner.request.post(`${ORIGIN}/api/v1/admin/invites`, { headers: { Origin: ORIGIN }, data: { note: "smoke" } });
  const other = await person("bob", { invite_token: (await invite.json()).token });
  const people = await (await owner.request.get(`${ORIGIN}/api/v1/people`)).json();
  const setRole = (role) =>
    owner.request.put(`${ORIGIN}/api/v1/${mine}/members/${people.items[0].id}`, { headers: { Origin: ORIGIN }, data: { role } });
  const given = await setRole("viewer");
  if (!given.ok()) throw new Error(`share: ${given.status()} ${await given.text()}`);
  await go(other, "/shared");
  const actions = other.getByRole("button", { name: "Actions for plan.txt" });
  await actions.click();
  const offered = await item(other, "Version history…").count();
  const share = (await (await other.request.get(`${ORIGIN}/api/v1/received-shares`)).json()).items[0].share_id;
  const denied = (await other.request.get(`${ORIGIN}/api/v1/received-shares/${share}/${mine}/versions`)).status();
  check("a person who may only view is not offered it, and the server refuses", offered === 0 && denied === 403, `${offered}, ${denied}`);

  await setRole("editor");
  await go(other, "/shared");
  await other.getByRole("cell", { name: "Can edit", exact: true }).waitFor();
  await actions.click();
  await item(other, "Version history…").click();
  await earlier(other).first().waitFor();
  const by = await dialog(other).innerText();
  const name = (await (await owner.request.get(`${ORIGIN}/api/v1/accounts/me`)).json()).display_name;
  check("a person who may edit sees the versions, with the owner's name", by.includes(name), `${name}`);

  await row(owner, "plan.txt").dblclick();
  await text(owner).waitFor();
  await earlier(other).first().click();
  const refused = await other.getByText(/open for editing/).waitFor().then(() => true, () => false);
  check("while the owner has it open, Restore is refused with the reason", refused && (await content(owner, mine)) === "first", refused);
  await other.screenshot({ path: `${SHOTS}/refused.png` });
  await owner.getByRole("button", { name: /^Close/ }).first().click();
  await text(owner).waitFor({ state: "detached" });
  await other.waitForTimeout(1500);
  await earlier(other).first().click();
  await other.getByText(/ is back\./).waitFor();
  const theirs = await content(owner, mine);
  check("once it is closed the editor restores it for everybody", theirs === "second", theirs);

  await shut(other);
  await other.getByRole("button", { name: "plan.txt", exact: true }).first().click();
  await text(other).waitFor();
  await text(other).click();
  await other.keyboard.press("Control+a");
  await other.keyboard.type("third");
  await other.waitForTimeout(500);
  await other.getByRole("button", { name: /^Close/ }).first().click();
  await until(() => content(owner, mine), "third");
  await go(owner, "/");
  await versions(owner, "plan.txt");
  const authors = await dialog(owner).innerText();
  const guest = people.items[0].name;
  check("the owner sees who saved a version", authors.includes(guest), guest);
  await owner.setViewportSize({ width: 380, height: 760 });
  await owner.waitForTimeout(300);
  await owner.screenshot({ path: `${SHOTS}/phone.png` });
  await owner.setViewportSize({ width: 1300, height: 900 });
  await shut(owner);

  await owner.getByRole("button", { name: "New folder" }).click();
  await owner.getByRole("dialog").getByRole("textbox").fill("Trips");
  await owner.keyboard.press("Enter");
  await row(owner, "Trips").click({ button: "right" });
  check("a folder has no version history", (await item(owner, "Version history…").count()) === 0, "folder menu");
  await owner.keyboard.press("Escape");
  check("no error on any page", errors.length === 0, errors.join("; ") || "none");
} finally {
  await browser.close();
}
console.log(`${passed}/${TOTAL} passed`);
process.exit(passed === TOTAL ? 0 : 1);
