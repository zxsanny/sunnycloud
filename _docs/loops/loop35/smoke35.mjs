// Loop 35 smoke: progress of a large upload in pieces, and the finishing request of the largest file; one person, a real
// server that is killed in the middle. Env: WEB, ORIGIN, ISSUER, TOKEN (first-run setup token; empty when alice has an account), WORK (a scratch folder),
// UNIT (the systemd unit of the API), UP (the command that starts what is down).
import { execSync, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium } = createRequire(process.env.WEB + "/package.json")("@playwright/test");
const { ORIGIN, ISSUER, TOKEN, WORK, UNIT, UP } = process.env;
const [MIB, GIB] = [2 ** 20, 2 ** 30];
const BLOCKS = 700;
const NAME = `film-${Date.now()}.bin`; // a second walk on the same server finds its own file
const TOTAL = 8;
let [n, passed] = [0, 0];
const check = (title, good, seen) => {
  n += 1;
  passed += good ? 1 : 0;
  console.log(`[${n}/${TOTAL}] ${good ? "PASS" : "FAIL"} ${title}: ${seen}`);
};
const wait = (ms) => new Promise((done) => setTimeout(done, ms));
const memory = () => {
  const pid = execSync(`systemctl --user show -p MainPID --value ${UNIT}`).toString().trim();
  return Number(/VmRSS:\s+(\d+)/.exec(readFileSync(`/proc/${pid}/status`, "utf8"))[1]) / 1024;
};
const browser = await chromium.launch();
try {
  mkdirSync(WORK, { recursive: true });
  const file = `${WORK}/${NAME}`;
  spawnSync("dd", ["if=/dev/urandom", `of=${file}`, "bs=2M", `count=${BLOCKS}`, "status=none"]);
  const context = await browser.newContext();
  const page = await context.newPage();
  page.setDefaultTimeout(30_000);
  await fetch(`${ISSUER}/__control/user`, { method: "POST", body: JSON.stringify({ user: "alice" }) });
  const headers = { Origin: ORIGIN };
  const start = await page.request.post(`${ORIGIN}/api/v1/auth/login-attempts`, {
    headers,
    data: { provider: "oidc", return_to: "/", client_kind: "web", ...(TOKEN && { setup_token: TOKEN }) },
  });
  await page.goto((await start.json()).authorization_url);
  await page.waitForURL(`${ORIGIN}/`);
  await page.getByText("This folder is empty").waitFor();
  const root = (await (await page.request.get(`${ORIGIN}/api/v1/nodes/root`)).json()).node_id;

  const declare = async (declared_size) => {
    const answer = await page.request.post(`${ORIGIN}/api/v1/uploads`, {
      headers,
      data: { parent_id: root, name: "huge.bin", declared_size, client_key: crypto.randomUUID() },
    });
    return `${answer.status()} ${(await answer.json()).code}`;
  };
  const over = await declare(500 * GIB + 1);
  check("500 GiB and one byte is refused for its size", over === "413 size_too_large", over);
  const largest = await declare(500 * GIB);
  check("500 GiB passes the size limit; only the storage limit of the account stops it", /^507 /.test(largest), largest);

  let sent = [];
  context.on("request", (request) => {
    const block = /\/uploads\/[^/]+\/blocks\/(\d+)$/.exec(request.url());
    if (block && request.method() === "PUT") sent.push(Number(block[1]));
  });
  const choose = () => page.getByLabel("Choose files to upload").setInputFiles([file]);
  await choose();
  while (sent.length < 420) await wait(20);
  execSync(`systemctl --user kill -s KILL ${UNIT}`);
  await wait(300);
  const before = new Set(sent).size;
  await page.goto("about:blank");
  spawnSync("bash", ["-c", UP], { stdio: "ignore" });
  while (!(await fetch(`${ORIGIN}/api/v1/server-info`).then((r) => r.ok, () => false))) await wait(200);
  sent = [];
  await page.goto(`${ORIGIN}/`);
  // The page offers to continue what stopped with the tab.
  const [chooser] = await Promise.all([
    page.waitForEvent("filechooser"),
    page.getByRole("button", { name: "Select file", exact: true }).click(),
  ]);
  await chooser.setFiles([file]);
  const row = page.getByRole("row", { name: NAME, exact: true });
  await row.waitFor({ timeout: 60_000 });
  const again = before + new Set(sent).size - BLOCKS;
  check("the server was killed in the middle, past the first piece", before > 256 && before < BLOCKS, `${before} of ${BLOCKS} blocks`);
  check("after it only the unsaved blocks are sent again, at most 16 MiB", again >= 0 && again <= 8, `${again} blocks`);

  const list = await (await page.request.get(`${ORIGIN}/api/v1/nodes/${root}/children`)).json();
  const got = await page.request.get(`${ORIGIN}/api/v1/nodes/${list.items.find((i) => i.name === NAME).node_id}/content`, { timeout: 60_000 });
  const sha = (bytes) => createHash("sha256").update(bytes).digest("hex");
  const equal = sha(await got.body()) === sha(readFileSync(file));
  check("the file comes back unchanged", equal, equal);

  const finish = JSON.stringify({
    upload_id: crypto.randomUUID(),
    parent_id: root,
    name: "huge.bin",
    blocklist: Array.from({ length: 256_000 }, () => "a".repeat(64)),
  });
  const cookies = (await context.cookies()).map((c) => `${c.name}=${c.value}`).join("; ");
  const post = () =>
    fetch(`${ORIGIN}/api/v1/commits`, {
      method: "POST",
      headers: { ...headers, "Content-Type": "application/json", Cookie: cookies },
      body: finish,
    }).then(async (r) => `${r.status} ${(await r.json()).code}`);
  const one = await post();
  check("the finishing request of 500 GiB is read whole", /upload_session_gone|not_found/.test(one), `${one}, ${(finish.length / MIB).toFixed(1)} MiB`);
  const calm = memory();
  let peak = calm;
  const watch = setInterval(() => (peak = Math.max(peak, memory())), 20);
  const many = await Promise.all(Array.from({ length: 12 }, post));
  clearInterval(watch);
  check("12 of them at once are all answered", many.every((m) => m === one), [...new Set(many)].join(", "));
  check("and use bounded memory", peak - calm < 500, `${calm.toFixed(0)} MB before, ${peak.toFixed(0)} MB at most`);
} catch (error) {
  for (const context of browser.contexts())
    for (const open of context.pages()) await open.screenshot({ path: `${WORK}/stopped.png` });
  console.log("STOPPED", error.message.slice(0, 600));
} finally {
  await browser.close();
  console.log(`${passed}/${TOTAL}`);
  process.exitCode = passed === TOTAL ? 0 : 1;
}
