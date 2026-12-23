// Loop 23 smoke: two people edit text and code files together on a real server. Env: WEB, ORIGIN, ISSUER, TOKEN
// (first-run setup token), SHOTS, RESTART (a command that kills the API and starts it again).
import { execSync } from "node:child_process";
import { createRequire } from "node:module";
const { chromium } = createRequire(process.env.WEB + "/package.json")(
  "@playwright/test",
);
const { ORIGIN, ISSUER, TOKEN, SHOTS, RESTART } = process.env;
const headers = { Origin: ORIGIN };
const TOTAL = 14;
let n = 0;
let passed = 0;
const check = (title, good, seen = "") => {
  n += 1;
  passed += good ? 1 : 0;
  console.log(`[${n}/${TOTAL}] ${good ? "PASS" : "FAIL"} ${title} ${seen}`);
};
const browser = await chromium.launch();
const errors = [];
async function go(page, url) {
  for (let tries = 0; ; tries += 1) {
    try {
      return await page.goto(url);
    } catch (error) {
      if (tries > 5 || !error.message.includes("ERR_NETWORK_CHANGED"))
        throw error;
    }
  }
}
async function person(user, extra) {
  const context = await browser.newContext({
    viewport: { width: 1200, height: 800 },
    permissions: ["clipboard-read", "clipboard-write"],
  });
  const page = await context.newPage();
  page.setDefaultTimeout(20_000);
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (/Content Security Policy/i.test(message.text()))
      errors.push(message.text());
  });
  await fetch(`${ISSUER}/__control/user`, {
    method: "POST",
    body: JSON.stringify({ user }),
  });
  const start = await page.request.post(
    `${ORIGIN}/api/v1/auth/login-attempts`,
    {
      headers,
      data: { provider: "oidc", return_to: "/", client_kind: "web", ...extra },
    },
  );
  await go(page, (await start.json()).authorization_url);
  await page.waitForURL(`${ORIGIN}/`);
  return page;
}
const until = async (what, ms = 20_000) => {
  for (const end = Date.now() + ms; Date.now() < end;) {
    if (await what()) return true;
    await new Promise((done) => setTimeout(done, 150));
  }
  return false;
};
const open = (page, name) =>
  page.getByRole("row", { name, exact: true }).dblclick();
const box = (page) => page.locator(".cm-content");
// Without the names at the others' cursors.
const lines = (page) =>
  box(page).evaluate((el) =>
    [...el.querySelectorAll(".cm-line")]
      .map((line) => {
        const copy = line.cloneNode(true);
        for (const mark of copy.querySelectorAll(".cm-person")) mark.remove();
        return copy.textContent;
      })
      .join("\n"),
  );
const status = (page, text) =>
  page.getByRole("status").filter({ hasText: text }).first().waitFor();
const close = (page) =>
  page.getByRole("button", { name: "Close", exact: true }).first().click();
const isColoured = (page) =>
  box(page).evaluate((el) => {
    const plain = getComputedStyle(el).color;
    return [...el.querySelectorAll("span")].some(
      (span) => getComputedStyle(span).color !== plain,
    );
  });

try {
  const ann = await person("alice", { setup_token: TOKEN });
  const files = {
    "notes.txt": "first line\r\nsecond line\r\n",
    "page.html":
      "<!DOCTYPE html>\n<style>p { color: red }</style>\n<script>window.hostile = 1</script>\n",
    "tool.py": "def add(a, b):\n    return a + b  # sum\n",
    "run.sh": 'for f in *; do echo "$f"; done\n',
    "start.cmd": "@echo off\nset NAME=x\n",
    "logo.svg": '<svg onload="window.hostile = 1"><rect width="1"/></svg>\n',
    "style.css": "p { color: red; }\n",
    "app.js": "const a = 1; // one\n",
    "binary.txt": Buffer.from([0xff, 0xfe, 0, 1]),
  };
  await ann
    .locator('input[type="file"]')
    .first()
    .setInputFiles(
      Object.entries(files).map(([name, text]) => ({
        name,
        mimeType: "application/octet-stream",
        buffer: Buffer.from(text),
      })),
    );
  for (const name of Object.keys(files))
    await ann.getByRole("row", { name, exact: true }).waitFor();
  const root = (
    await (await ann.request.get(`${ORIGIN}/api/v1/accounts/me`)).json()
  ).root_node_id;
  const list = async () =>
    (
      await (
        await ann.request.get(`${ORIGIN}/api/v1/nodes/${root}/children`)
      ).json()
    ).items;
  const found = await list();
  const idOf = (name) => found.find((item) => item.name === name).node_id;
  const content = async (name) =>
    (
      await ann.request.get(`${ORIGIN}/api/v1/nodes/${idOf(name)}/content`)
    ).text();

  const plain = [];
  for (const name of [
    "page.html",
    "tool.py",
    "run.sh",
    "start.cmd",
    "logo.svg",
    "style.css",
    "app.js",
  ]) {
    await open(ann, name);
    await box(ann).waitFor();
    if (!(await until(() => isColoured(ann), 5_000))) plain.push(name);
    if (name === "page.html")
      await ann.screenshot({ path: `${SHOTS}/code.png` });
    await close(ann);
  }
  check(
    "seven code file types open with colours",
    plain.length === 0,
    plain.join(),
  );
  const hostile = await ann.evaluate(() => window.hostile);
  check(
    "a page and a picture with a script open as source and run nothing",
    hostile === undefined,
  );
  await open(ann, "binary.txt");
  await ann.getByText("not plain text").waitFor();
  check("a file that is not text is refused with a word why", true);
  await close(ann);

  const invite = await ann.request.post(`${ORIGIN}/api/v1/admin/invites`, {
    headers,
    data: { note: "smoke" },
  });
  const bob = await person("bob", {
    invite_token: (await invite.json()).token,
  });
  const me = await (
    await bob.request.get(`${ORIGIN}/api/v1/accounts/me`)
  ).json();
  const role = (wanted) =>
    ann.request.put(
      `${ORIGIN}/api/v1/nodes/${idOf("notes.txt")}/members/${me.id}`,
      {
        headers,
        data: { role: wanted },
      },
    );
  const granted = await role("editor");
  if (!granted.ok()) throw new Error(`share: ${granted.status()}`);
  await go(bob, `${ORIGIN}/shared`);
  await open(ann, "notes.txt");
  await box(ann).waitFor();
  const share = await (
    await bob.request.get(`${ORIGIN}/api/v1/received-shares`)
  ).json();
  if (share.items.length !== 1) throw new Error("bob has no share");
  await bob.getByText("notes.txt").first().dblclick();
  await box(bob).waitFor();
  await ann.getByText("Also here: Bob Builder").waitFor();
  check("each sees who else has the file open", true);

  await box(ann).press("Control+Home");
  await box(bob).press("Control+End");
  await Promise.all([
    ann.keyboard.type("ann writes at the top\n", { delay: 15 }),
    bob.keyboard.type("bob writes at the end", { delay: 15 }),
  ]);
  const merged =
    "ann writes at the top\nfirst line\nsecond line\nbob writes at the end";
  const same = await until(
    async () => (await lines(ann)) === merged && (await lines(bob)) === merged,
  );
  check(
    "both type at once and both see one text",
    same,
    same ? "" : await lines(ann),
  );
  await ann.locator(".cm-person-name").first().waitFor({ state: "attached" });
  await ann.screenshot({ path: `${SHOTS}/together.png` });

  await status(ann, "All changes are saved.");
  check(
    "it is saved by itself, with the line ends of the file",
    (await content("notes.txt")) === merged.replaceAll("\n", "\r\n"),
  );

  await ann.context().setOffline(true);
  await status(ann, "Offline");
  await box(ann).press("Control+Home");
  await ann.keyboard.type("OFFLINE ");
  await status(ann, "Your changes are kept on this page");
  await box(bob).press("Control+End");
  await bob.keyboard.type("!");
  await ann.context().setOffline(false);
  const back = "OFFLINE " + merged + "!";
  check(
    "what is typed offline arrives when the connection is back",
    await until(
      async () => (await lines(ann)) === back && (await lines(bob)) === back,
    ),
  );

  await box(bob).press("Control+End");
  await bob.keyboard.type("KEPT");
  await status(bob, "Saving.");
  execSync(RESTART, { stdio: "ignore" });
  const kept = await until(
    async () =>
      (await lines(ann)) === back + "KEPT" &&
      (await content("notes.txt").catch(() => "")).endsWith("!KEPT"),
    60_000,
  );
  check("a killed server loses nothing it had confirmed", kept);
  await status(ann, "All changes are saved.");
  await ann.keyboard.press("Control+Home");
  await ann.keyboard.type("on ");
  check(
    "both go on after the restart, in the same text",
    await until(
      async () => (await lines(bob)) === "on " + back + "KEPT",
      30_000,
    ),
  );

  await role("viewer");
  await status(bob, "You can read this file, not change it.");
  await box(bob).press("Control+End");
  await bob.keyboard.type("no");
  await ann.keyboard.type("x");
  const viewer = "on x" + back + "KEPT";
  check(
    "a person who may only view sees changes and makes none",
    await until(
      async () =>
        (await lines(bob)) === viewer && (await lines(ann)) === viewer,
    ),
  );
  await role("editor");
  await status(bob, "saved");

  await bob.evaluate(
    (text) => navigator.clipboard.writeText(text),
    "x".repeat(3 << 20),
  );
  await box(bob).press("Control+End");
  await bob.keyboard.press("Control+v");
  await bob.getByText("over 2 MB with your last changes").waitFor();
  await box(bob).waitFor();
  check(
    "a paste over the limit is taken back and said, and the text stays",
    await until(async () => (await lines(bob)) === viewer),
  );

  // The file goes to the trash before the save is due, and comes back.
  await box(ann).press("Control+Home");
  await ann.keyboard.type("LAST ");
  await status(ann, "Saving.");
  const trashed = await ann.request.delete(
    `${ORIGIN}/api/v1/nodes/${idOf("notes.txt")}`,
    { headers },
  );
  await ann.getByText("not there any more").waitFor();
  const restored = await ann.request.post(
    `${ORIGIN}/api/v1/trash-items/${idOf("notes.txt")}/restorations`,
    { headers, data: {} },
  );
  check(
    "an edit made just before the file went to the trash is there when it is restored",
    trashed.ok() &&
      restored.ok() &&
      (await until(
        async () => (await content("notes.txt")).startsWith("LAST on x"),
        70_000,
      )),
    `${trashed.status()} ${restored.status()}`,
  );
  check("no conflict copy was made", (await list()).length === found.length);
  check(
    "no page raised an error and the content policy held",
    errors.length === 0,
    errors.join(" | "),
  );
} catch (error) {
  console.log("STOPPED", error.message);
} finally {
  await browser.close();
}
console.log(`${passed}/${TOTAL}`);
process.exit(passed === TOTAL ? 0 : 1);
