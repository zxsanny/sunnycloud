// Loop 31 smoke: adding files to a vault does not flicker, names of 256 letters; a real server with the vault. Env: WEB, ORIGIN, ISSUER, TOKEN (first-run
// setup token), SHOTS.
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium } = createRequire(process.env.WEB + "/package.json")(
  "@playwright/test",
);
const { ORIGIN, ISSUER, TOKEN, SHOTS } = process.env;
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
const bytes = (name) => Buffer.byteLength(name);
const long = (start, end) =>
  start + "щ".repeat(256 - start.length - end.length) + end;
const file = (name, text = `SMOKE31 ${name}`) => ({
  name,
  mimeType: "text/plain",
  buffer: Buffer.from(text),
});
async function add(page, files) {
  await page.locator("button:enabled", { hasText: "Add files" }).waitFor();
  await page.locator("[data-vault-picker]").setInputFiles(files);
}
async function unlock(page) {
  await page.getByLabel("Passphrase", { exact: true }).fill(PHRASE);
  await press(page, "Open");
}
try {
  const owner = await person("alice", { setup_token: TOKEN });
  const top = await make(owner, PHRASE, "Family");
  const { items } = await (
    await owner.request.get(`${ORIGIN}/api/v1/vaults`)
  ).json();
  const root = items[0].root_node_id;
  const panel = owner.getByRole("complementary", { name: /Transfers/ });

  await add(owner, [file("first.txt")]);
  await row(owner, "first.txt").waitFor();
  await panel.getByText("Added to the vault", { exact: true }).waitFor();
  await panel.getByRole("button", { name: "Dismiss first.txt" }).click();
  await owner.evaluate(() => {
    const seen = { withoutList: 0, heights: [], tops: [], texts: [] };
    window.seen = seen;
    const note = (list, value) => list.includes(value) || list.push(value);
    const look = () => {
      if (!document.querySelector("[data-entry]")) seen.withoutList += 1;
      const first = document.querySelector("[data-entry]");
      if (first) note(seen.tops, Math.round(first.getBoundingClientRect().top));
      const aside = document.querySelector(
        'aside[aria-labelledby="vault-jobs-h"]',
      );
      if (aside) {
        note(seen.heights, aside.clientHeight);
        note(seen.texts, aside.querySelector("p")?.textContent.trim());
      }
      requestAnimationFrame(look);
    };
    look();
  });
  const many = Array.from({ length: 30 }, (_, at) =>
    file(`scan ${String(at).padStart(2, "0")}.bin`, "x".repeat(300_000 + at)),
  );
  await add(owner, many);
  await panel.getByText(/of 30 added/).waitFor();
  const box = await panel.boundingBox();
  await owner.screenshot({ path: `${SHOTS}/adding.png` });
  await panel
    .getByText("Added to the vault", { exact: true })
    .waitFor({ timeout: 90_000 });
  await row(owner, "scan 29.bin").waitFor();
  const seen = await owner.evaluate(() => window.seen);
  check(
    "the list stays while 30 files are added, and does not move",
    seen.withoutList === 0 && seen.tops.length === 1,
    `frames without the list ${seen.withoutList}, tops ${seen.tops}`,
  );
  check(
    "the progress is at the bottom right and keeps its height",
    box.x + box.width > 1200 &&
      box.y + box.height > 800 &&
      seen.heights.length === 1,
    `right ${Math.round(box.x + box.width)} of 1300, bottom ${Math.round(box.y + box.height)} of 900, heights ${seen.heights}`,
  );
  check(
    "it counts up to the end",
    seen.texts.some((t) => /^\d+ of 30 added$/.test(t)) &&
      seen.texts.at(-1) === "Added to the vault",
    `${seen.texts.length} texts, last "${seen.texts.at(-1)}"`,
  );
  await panel.getByRole("button", { name: "Dismiss 30 files" }).click();

  const invoice =
    "Рахунок-фактура за консультаційні послуги згідно договору 17.pdf";
  const name = long("Рахунок ", ".txt");
  await add(owner, [file(invoice), file(name)]);
  await row(owner, name).waitFor();
  await row(owner, invoice).waitFor();
  check(
    "a name like the reported one and one of 256 Ukrainian letters are added",
    bytes(invoice) > 104 && [...name].length === 256,
    `${bytes(invoice)} and ${bytes(name)} bytes`,
  );
  const stored = await (
    await owner.request.get(`${ORIGIN}/api/v1/nodes/${root}/children?limit=200`)
  ).json();
  const lengths = [...new Set(stored.items.map((node) => node.name.length))];
  check(
    "the server sees one length for every name and no name",
    lengths.join() === "1444" && !JSON.stringify(stored).includes("scan"),
    `${stored.items.length} entries, lengths ${lengths}`,
  );

  await go(owner, top);
  await unlock(owner);
  await row(owner, name).waitFor();
  const [saved] = await Promise.all([
    owner.waitForEvent("download"),
    row(owner, name).dblclick(),
  ]);
  const text = readFileSync(await saved.path(), "utf8");
  check(
    "after a reload the long name is read, and the file is saved under a name a disk takes",
    text === `SMOKE31 ${name}` &&
      bytes(saved.suggestedFilename()) <= 255 &&
      saved.suggestedFilename().endsWith(".txt"),
    `${bytes(saved.suggestedFilename())} bytes, ends ${saved.suggestedFilename().slice(-6)}`,
  );

  await add(owner, [file(`щ${name}`)]);
  const refused = panel.getByRole("alert").filter({ hasText: "too long" });
  await refused.waitFor();
  const said = (await refused.innerText()).slice(-90);
  const alertBox = await refused.boundingBox();
  await owner.screenshot({ path: `${SHOTS}/too-long.png` });
  check(
    "257 letters are refused, and the panel says so, not the top of the page",
    said.includes("256 letters") && alertBox.y > 400,
    said.replaceAll("\n", " "),
  );

  const folder = long("Тека ", "");
  await press(owner, "New folder");
  await owner.getByRole("dialog").getByRole("textbox").fill(folder);
  await press(owner, "Create");
  await row(owner, folder).waitFor();
  await row(owner, "first.txt").click();
  await press(owner, "Move to…");
  const dialog = owner.getByRole("dialog", { name: /^Move/ });
  await dialog.getByRole("button", { name: folder }).click();
  await dialog.getByRole("button", { name: "Move here" }).click();
  await row(owner, "first.txt").waitFor({ state: "detached" });
  await row(owner, folder).dblclick();
  await row(owner, "first.txt").waitFor();
  await owner.screenshot({ path: `${SHOTS}/long-folder.png` });
  const wide = await owner.evaluate(
    () =>
      document.documentElement.scrollWidth >
      document.documentElement.clientWidth,
  );
  check(
    "a folder of 256 letters takes a file, and the page does not grow sideways",
    !wide,
    `sideways ${wide}`,
  );

  const plain = (body) =>
    owner.request.post(`${ORIGIN}/api/v1/nodes`, {
      headers: { Origin: ORIGIN },
      data: body,
    });
  const sealed = stored.items[0].name;
  const vaultFolder = await (
    await owner.request.get(`${ORIGIN}/api/v1/nodes/${root}`)
  ).json();
  const answer = await plain({
    parent_id: vaultFolder.parent_id,
    name: sealed,
  });
  check(
    "the long form is refused outside a vault",
    answer.status() >= 400 && answer.status() < 500,
    `${answer.status()} ${(await answer.text()).slice(0, 120)}`,
  );

  await go(owner, "/");
  await owner
    .locator('input[type="file"]')
    .first()
    .setInputFiles([file("ordinary.txt")]);
  await row(owner, "ordinary.txt").waitFor();
  check("an ordinary upload still works", true, "ordinary.txt is listed");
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
