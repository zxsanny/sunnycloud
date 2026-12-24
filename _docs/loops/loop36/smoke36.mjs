// Loop 36 smoke: an upload link from the owner's dialog to the visitor's files, on a real server.
// Env: WEB, ORIGIN, ISSUER, TOKEN (first-run setup token; empty when alice has an account), WORK (a scratch folder).
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium, devices } = createRequire(process.env.WEB + "/package.json")("@playwright/test");
const { ORIGIN, ISSUER, TOKEN, WORK } = process.env;
const FOLDER = `Wedding ${Date.now()}`;
const TOTAL = 14;
let [n, passed] = [0, 0];
const check = (title, good, seen) => {
  n += 1;
  passed += good ? 1 : 0;
  console.log(`[${n}/${TOTAL}] ${good ? "PASS" : "FAIL"} ${title}: ${seen}`);
};
const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
mkdirSync(WORK, { recursive: true });
const make = (name, bytes) => {
  spawnSync("dd", ["if=/dev/urandom", `of=${WORK}/${name}`, `bs=${bytes}`, "count=1", "iflag=fullblock", "status=none"]);
  return `${WORK}/${name}`;
};
const browser = await chromium.launch();
try {
  const owner = await (await browser.newContext()).newPage();
  owner.setDefaultTimeout(30_000);
  await fetch(`${ISSUER}/__control/user`, { method: "POST", body: JSON.stringify({ user: "alice" }) });
  const headers = { Origin: ORIGIN };
  const start = await owner.request.post(`${ORIGIN}/api/v1/auth/login-attempts`, {
    headers,
    data: { provider: "oidc", return_to: "/", client_kind: "web", ...(TOKEN && { setup_token: TOKEN }) },
  });
  await owner.goto((await start.json()).authorization_url);
  await owner.waitForURL(`${ORIGIN}/`);
  const root = (await (await owner.request.get(`${ORIGIN}/api/v1/nodes/root`)).json()).node_id;
  const made = await owner.request.post(`${ORIGIN}/api/v1/nodes`, { headers, data: { parent_id: root, name: FOLDER } });
  const folder = (await made.json()).node_id;
  const listing = async () =>
    (await (await owner.request.get(`${ORIGIN}/api/v1/nodes/${folder}/children`)).json()).items;
  await owner.reload();

  const dialog = owner.getByRole("dialog", { name: `Share ${FOLDER}` });
  const openDialog = async () => {
    await owner.getByRole("button", { name: `Actions for ${FOLDER}` }).click();
    await owner.getByRole("menuitem", { name: "Share…" }).click();
  };
  const newLink = async (password) => {
    await openDialog();
    if (password) {
      await dialog.getByRole("switch", { name: "Require a password" }).check();
      await dialog.getByLabel("Password", { exact: true }).fill(password);
    }
    await dialog.getByRole("button", { name: "Create link" }).click();
    const url = await dialog.locator("#share-url").textContent();
    await owner.screenshot({ path: `${WORK}/owner-created.png` });
    await dialog.getByRole("button", { name: "Done" }).click();
    return url;
  };
  const revokeAll = async () => {
    await openDialog();
    const buttons = dialog.getByRole("button", { name: /^Revoke link created/ });
    await buttons.first().waitFor();
    await owner.screenshot({ path: `${WORK}/owner-dialog.png`, fullPage: true });
    while ((await buttons.count()) > 0) {
      const before = await buttons.count();
      await buttons.first().click();
      await dialog.getByRole("button", { name: "Revoke link" }).click();
      while ((await dialog.locator("li").filter({ hasText: "Created" }).count()) >= before) await wait(50);
    }
    await dialog.getByRole("button", { name: "Close share dialog" }).click();
  };

  const url = await newLink();
  const context = await browser.newContext();
  const asked = [];
  context.on("request", (request) => asked.push(request));
  const visitor = await context.newPage();
  visitor.setDefaultTimeout(30_000);
  await visitor.goto(url);
  const heading = visitor.getByRole("heading", { name: `Send files to ${FOLDER}` });
  await heading.waitFor();
  const head = await visitor.getByText(/ left · Open until /).textContent();
  check("the visitor sees the folder, the space and the end", /^\s*10\.0 GB left/.test(head), head.trim());
  check("the token is out of the address", !visitor.url().includes("sc_shr_"), visitor.url());

  const small = make("photo.jpg", 300_000);
  const large = make("film.mp4", 40_000_000);
  const picker = visitor.getByLabel("Files to send");
  await picker.setInputFiles([small, large]);
  await visitor.getByText("2 of 2 received").waitFor();
  await visitor.screenshot({ path: `${WORK}/visitor.png`, fullPage: true });
  const items = await listing();
  const same = [];
  for (const [name, path] of [["photo.jpg", small], ["film.mp4", large]]) {
    const node = items.find((item) => item.name === name);
    const got = await owner.request.get(`${ORIGIN}/api/v1/nodes/${node.node_id}/content`);
    same.push(sha(await got.body()) === sha(readFileSync(path)));
  }
  check("a small and a large file arrive unchanged", same.every(Boolean), same.join(", "));

  await picker.setInputFiles([small]);
  await visitor.getByText("3 of 3 received").waitFor();
  const names = (await listing()).map((item) => item.name);
  check("a taken name replaces nothing", names.length === 3 && new Set(names).size === 3, names.join(" | "));

  // The connection is lost in the middle and comes back.
  const second = make("second.bin", 60_000_000);
  let cut = 0;
  await context.route("**/blocks/*", (route) => ((cut += 1) > 5 && cut < 12 ? route.abort() : route.continue()));
  await picker.setInputFiles([second]);
  await visitor.getByText("4 of 4 received").waitFor({ timeout: 90_000 });
  check("an upload goes on by itself after lost requests", cut >= 12, `${cut} block requests, 6 of them lost`);

  // The page is closed in the middle; the link is opened again and the same file picked.
  await context.unroute("**/blocks/*");
  const third = make("third.bin", 100_000_000);
  let sent = 0;
  await context.route("**/blocks/*", async (route) => {
    sent += 1;
    if (sent > 20) return; // never answered: the page is closed while they hang
    await route.continue();
  });
  await picker.setInputFiles([third]);
  while (sent <= 20) await wait(20);
  await wait(500);
  await visitor.goto("about:blank");
  await context.unrouteAll({ behavior: "ignoreErrors" });
  const stored = asked.length;
  await visitor.goto(url);
  await visitor.getByText(/^Stopped when the tab closed/).waitFor();
  const kept = await visitor.evaluate(async () => {
    const open = indexedDB.open("sunnycloud-transfer");
    await new Promise((done) => (open.onsuccess = done));
    const all = open.result.transaction("resume").objectStore("resume").getAll();
    await new Promise((done) => (all.onsuccess = done));
    return JSON.stringify([all.result, { ...localStorage }, { ...sessionStorage }]);
  });
  check("the browser keeps a record without the token", kept.includes("third.bin") && !kept.includes("sc_shr_"), `${kept.length} characters`);
  await picker.setInputFiles([third]);
  await visitor.getByText("1 of 1 received").waitFor();
  const again = asked.slice(stored).filter((request) => /\/blocks\/\d+$/.test(request.url())).length;
  check("a later visit sends only what is missing", again > 0 && again <= 34, `${again} of 48 blocks`);

  const others = asked.map((request) => new URL(request.url()).pathname).filter((path) => path.startsWith("/api/"));
  const strange = others.filter((path) => !path.startsWith("/api/v1/public-shares/") && path !== "/api/v1/server-info");
  check("the visitor's page asks for nothing but the link", strange.length === 0, [...new Set(strange)].join(", ") || "nothing else");

  // The keyboard alone, on a phone-sized page.
  const phone = await (await browser.newContext({ ...devices["Pixel 7"] })).newPage();
  phone.setDefaultTimeout(30_000);
  await phone.goto(url);
  await phone.getByRole("button", { name: "Choose files" }).waitFor();
  let chooser = null;
  for (let i = 0; i < 10 && chooser === null; i += 1) {
    await phone.keyboard.press("Tab");
    if (!(await phone.getByRole("button", { name: "Choose files" }).evaluate((node) => node === document.activeElement))) continue;
    const opened = phone.waitForEvent("filechooser");
    await wait(300); // the browser is told to report the chooser first
    await phone.keyboard.press("Enter");
    chooser = await opened;
  }
  writeFileSync(`${WORK}/a very long name of a file that a phone cannot show on one line.txt`, "hello");
  await chooser.setFiles([`${WORK}/a very long name of a file that a phone cannot show on one line.txt`]);
  await phone.getByText("1 of 1 received").waitFor();
  const overflow = await phone.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  await phone.screenshot({ path: `${WORK}/phone.png`, fullPage: true });
  check("a phone-sized page works with the keyboard alone, without sideways scrolling", overflow <= 0, `${overflow} px over`);

  // The owner's view of it.
  await owner.goto(`${ORIGIN}/folders/${folder}`);
  await owner.getByRole("button", { name: "Actions for photo.jpg" }).click();
  await owner.getByRole("menuitem", { name: /version/i }).click();
  const line = await owner.getByText(/Received through an upload link/).first().textContent();
  check("the version history names the link", true, line.trim().replace(/\s+/g, " "));
  await owner.keyboard.press("Escape");
  await owner.goto(`${ORIGIN}/`);

  // Revoked in the middle of an upload.
  const fourth = make("fourth.bin", 60_000_000);
  await context.route("**/blocks/*", async (route) => {
    await wait(400);
    await route.continue();
  });
  await picker.setInputFiles([fourth]);
  await visitor.getByText(/ of 60\.0 MB$/).waitFor();
  await revokeAll();
  const revoked = Date.now();
  await visitor.getByRole("heading", { name: "This link isn't available" }).waitFor();
  await visitor.screenshot({ path: `${WORK}/ended.png` });
  check("a revoke ends a running upload with the \"not available\" page", Date.now() - revoked < 5000, `${Date.now() - revoked} ms after the last revoke`);
  check("nothing of it is saved", !(await listing()).some((item) => item.name === "fourth.bin"), "not in the folder");
  await visitor.goto(url);
  await visitor.getByRole("heading", { name: "This link isn't available" }).waitFor();
  check("the link stays closed", true, "opened again");

  const locked = await newLink("open sesame");
  const guest = await (await browser.newContext()).newPage();
  guest.setDefaultTimeout(30_000);
  await guest.goto(locked);
  await guest.getByLabel("Password").fill("open sesame");
  await guest.getByRole("button", { name: "Unlock" }).click();
  await guest.getByLabel("Files to send").setInputFiles([small]);
  await guest.getByText("1 of 1 received").waitFor();
  check("a link with a password takes files after the password", true, "received");
  await revokeAll();
} catch (error) {
  let i = 0;
  for (const context of browser.contexts())
    for (const open of context.pages()) await open.screenshot({ path: `${WORK}/stopped${(i += 1)}.png` });
  console.log("STOPPED", error.message.slice(0, 900));
} finally {
  await browser.close();
  console.log(`${passed}/${TOTAL}`);
  process.exitCode = passed === TOTAL ? 0 : 1;
}
