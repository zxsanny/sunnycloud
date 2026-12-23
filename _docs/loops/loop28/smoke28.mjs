// Loop 28 smoke: two people edit workbooks together on a real server. Env: WEB, ORIGIN, ISSUER, TOKEN (first-run setup
// token), SHOTS, RESTART (a command that kills the API and starts it again), SAMPLES (a folder with showcase.xlsx,
// 1-Book1.xlsx, 2-MergeCell.xlsx and big.xlsx, a sheet of 50,000 rows).
import { execSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium } = createRequire(process.env.WEB + "/package.json")(
  "@playwright/test",
);
const { ORIGIN, ISSUER, TOKEN, SHOTS, RESTART, SAMPLES } = process.env;
const headers = { Origin: ORIGIN };
const TOTAL = 26;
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
    viewport: { width: 1280, height: 800 },
    colorScheme: user === "bob" ? "dark" : "light",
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
const open = (page, name) => page.getByRole("row", { name }).first().dblclick();
const status = (page, text) =>
  page.getByRole("status").filter({ hasText: text }).first().waitFor();
const close = (page) =>
  page.getByRole("button", { name: "Close", exact: true }).first().click();
const place = (page) => page.getByLabel("Selected cells").innerText();
const line = (page) => page.getByLabel("What is in the cell");
const canvas = (page) => page.locator("canvas");
const press = async (page, ...keys) => {
  for (const key of keys) await page.keyboard.press(key);
};
const opened = (page) => page.getByRole("tab").first().waitFor();
/** Goes to a cell of a column up to Z by the keyboard. */
async function goTo(page, cell) {
  await press(page, "Control+Home");
  await until(async () => /^A1/.test(await place(page)));
  const [, letter, row] = /([A-Z])(\d+)/.exec(cell);
  // Past merged cells at the top: down first in column A.
  while (Number(/\d+/.exec(await place(page))[0]) < Number(row)) {
    const before = await place(page);
    await press(page, "ArrowDown");
    await until(async () => (await place(page)) !== before, 3_000);
  }
  while ((await place(page))[0] < letter) {
    const before = await place(page);
    await press(page, "ArrowRight");
    await until(async () => (await place(page)) !== before, 3_000);
  }
  if ((await place(page)) !== cell)
    throw new Error(`at ${await place(page)}, not ${cell}`);
  // The line above follows a moment later.
  await page.waitForTimeout(60);
}
const read = async (page, cell) => {
  await goTo(page, cell);
  return line(page).inputValue();
};
const reads = (page, cell, text) =>
  until(async () => (await read(page, cell)) === text, 15_000);

try {
  const ann = await person("alice", { setup_token: TOKEN });
  const loaded = [];
  ann.on("request", (request) => loaded.push(request.url()));
  const names = [
    "showcase.xlsx",
    "1-Book1.xlsx",
    "2-MergeCell.xlsx",
    "big.xlsx",
  ];
  await ann
    .locator('input[type="file"]')
    .first()
    .setInputFiles([
      ...names.map((name) => ({
        name,
        mimeType: "application/octet-stream",
        buffer: readFileSync(`${SAMPLES}/${name}`),
      })),
      {
        name: "junk.xlsx",
        mimeType: "application/octet-stream",
        buffer: Buffer.from("no workbook"),
      },
    ]);
  for (const name of [...names, "junk.xlsx"])
    await ann.getByRole("row", { name }).first().waitFor();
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
  /** A part of the saved file; undefined when it is not there. */
  const part = async (name, path) => {
    const answer = await ann.request.get(
      `${ORIGIN}/api/v1/nodes/${idOf(name)}/content`,
    );
    writeFileSync(`${SHOTS}/saved.xlsx`, await answer.body());
    try {
      return execSync(`unzip -p ${SHOTS}/saved.xlsx '${path}'`, {
        stdio: ["ignore", "pipe", "ignore"],
      }).toString();
    } catch {
      return undefined;
    }
  };

  check(
    "the engine is not loaded before a workbook is opened",
    !loaded.some((url) => /sunnycloud_excel/.test(url)),
  );
  await open(ann, "junk.xlsx");
  await ann.getByText("cannot be edited here").waitFor();
  check("a file that is no workbook is refused with a word why", true);
  await close(ann);
  await open(ann, "showcase.xlsx");
  await opened(ann);
  check(
    "a double click opens the workbook with its sheets",
    (await ann.getByRole("tab").allInnerTexts()).join() ===
      "Dashboard,Formulas,Data" &&
      (await line(ann).inputValue()) === "Q3 Sales Dashboard",
  );
  check(
    "the engine came as WebAssembly, in a worker",
    loaded.some((url) => /sunnycloud_excel.*\.wasm/.test(url)) &&
      ann.workers().some((worker) => /sheet\.worker/.test(worker.url())),
  );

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
      `${ORIGIN}/api/v1/nodes/${idOf("showcase.xlsx")}/members/${me.id}`,
      { headers, data: { role: wanted } },
    );
  const granted = await role("editor");
  if (!granted.ok()) throw new Error(`share: ${granted.status()}`);
  await go(bob, `${ORIGIN}/shared`);
  await bob.getByText("showcase.xlsx").first().dblclick();
  await opened(bob);

  // Both type at once.
  await goTo(ann, "A14");
  await goTo(bob, "B14");
  await Promise.all([
    (async () => {
      await ann.keyboard.type("from ann", { delay: 5 });
      await press(ann, "Tab");
      await ann.keyboard.type("right of it\n", { delay: 5 });
    })(),
    bob.keyboard.type("12\n34\n=B14+B15\n", { delay: 5 }),
  ]);
  check(
    "both type at once and see one workbook",
    // Ann's Tab went to B14, where Bob typed too: whichever came last stands, for both.
    (await reads(bob, "A14", "from ann")) &&
      (await reads(ann, "B16", "=B14+B15")) &&
      (await read(ann, "B14")) === (await read(bob, "B14")),
  );
  await goTo(ann, "D18");
  await status(ann, "All changes");
  await ann.waitForTimeout(400);
  await bob.screenshot({ path: `${SHOTS}/two-dark.png` });
  check(
    "each sees who else is there",
    await bob.getByText("Also here:").first().isVisible(),
  );

  // Typed while a row goes in above.
  await goTo(ann, "A5");
  await goTo(bob, "A20");
  await ann.getByRole("button", { name: "Rows and columns" }).click();
  await Promise.all([
    ann.getByRole("menuitem", { name: "Insert row above" }).click(),
    bob.keyboard.type("below"),
  ]);
  await press(bob, "Enter");
  check(
    "a value typed while a row is put in above lands in the row its author saw",
    (await reads(ann, "A21", "below")) && (await reads(bob, "A21", "below")),
  );
  check("formulas follow the rows", await reads(bob, "B17", "=B15+B16"));

  // Undo of one's own.
  await goTo(ann, "A22");
  await ann.keyboard.type("oops\n");
  await goTo(bob, "A23");
  await bob.keyboard.type("stays\n");
  await reads(ann, "A23", "stays");
  await press(ann, "Control+z");
  check(
    "undo takes back only one's own last edit",
    (await reads(bob, "A22", "")) && (await reads(bob, "A23", "stays")),
  );
  await press(ann, "Control+y");
  check("and redo brings it again", await reads(bob, "A22", "oops"));
  await goTo(ann, "A22");
  await press(ann, "Delete");
  check("Delete empties the cell", await reads(bob, "A22", ""));

  // The clipboard.
  await goTo(ann, "B17");
  await press(ann, "Control+c");
  await ann.waitForTimeout(300);
  await press(ann, "ArrowRight", "Control+v");
  check("a copied formula moves along", await reads(bob, "C17", "=C15+C16"));
  await ann.evaluate(() =>
    navigator.clipboard.writeText('x\t"two\nlines"\n5\ty'),
  );
  await goTo(ann, "A25");
  await press(ann, "Control+v");
  check(
    "a table from another program is pasted cell by cell",
    (await reads(bob, "A26", "5")) && (await reads(bob, "B26", "y")),
  );

  // The line above, and looks.
  await goTo(ann, "B27");
  await line(ann).click();
  await line(ann).fill("=SUM(B15:B16)");
  await press(ann, "Enter");
  check(
    "a formula is typed in the line above",
    await reads(bob, "B27", "=SUM(B15:B16)"),
  );
  await goTo(ann, "B27");
  await press(ann, "Control+b");
  await ann.getByRole("button", { name: "Fill colour" }).click();
  await ann.getByRole("menuitem", { name: "Yellow", exact: true }).click();
  await ann.getByLabel("Number format").selectOption("percent");
  await goTo(bob, "B27");
  check(
    "bold and a number format reach the other",
    await until(
      async () =>
        (await bob
          .getByRole("button", { name: "Bold" })
          .getAttribute("aria-pressed")) === "true" &&
        (await bob.getByLabel("Number format").inputValue()) === "percent",
    ),
  );

  // Sheets.
  await bob.getByRole("button", { name: "New sheet" }).click();
  await ann.getByRole("tab", { name: "Sheet4" }).dblclick();
  await ann.getByLabel("Name of the sheet").fill("Notes");
  await press(ann, "Enter");
  await bob.getByRole("tab", { name: "Notes" }).waitFor();
  await ann.getByRole("tab", { name: "Notes" }).click();
  await ann.keyboard.type("kept\n");
  await ann.getByRole("tab", { name: "Dashboard" }).click();
  check("a new sheet and its new name reach the other", true);

  // Offline, then a killed server.
  await bob.getByRole("tab", { name: "Dashboard" }).click();
  await goTo(bob, "A30");
  await bob.context().setOffline(true);
  await bob.keyboard.type("offline\n");
  await status(bob, "Offline");
  await goTo(ann, "A31");
  await ann.keyboard.type("meanwhile\n");
  await bob.context().setOffline(false);
  check(
    "what is typed offline arrives when the connection is back",
    (await reads(ann, "A30", "offline")) &&
      (await reads(bob, "A31", "meanwhile")),
  );
  await goTo(ann, "A32");
  await ann.keyboard.type("KEPT\n");
  await status(ann, "Saving.");
  execSync(RESTART, { stdio: "ignore" });
  const strings = () =>
    part("showcase.xlsx", "xl/sharedStrings.xml").then(
      async (text) =>
        (text ?? "") +
        ((await part("showcase.xlsx", "xl/worksheets/sheet1.xml")) ?? ""),
    );
  const kept = await until(
    async () => /KEPT/.test(await strings().catch(() => "")),
    60_000,
  );
  check("a killed server loses nothing it had confirmed", kept);
  await status(ann, "All changes are saved.");
  const before = execSync(
    `unzip -p '${SAMPLES}/showcase.xlsx' 'xl/charts/chart*.xml'`,
  ).toString();
  check(
    "the chart nobody touched is still in the saved file",
    before.length > 0 &&
      ((await part("showcase.xlsx", "xl/charts/chart*.xml")) ?? "").includes(
        "Revenue by region",
      ),
  );

  await role("viewer");
  await status(bob, "You can read this file, not change it.");
  await goTo(bob, "A33");
  await bob.keyboard.type("no");
  await goTo(ann, "A34");
  await ann.keyboard.type("seen\n");
  check(
    "a person who may only view sees changes and makes none",
    (await reads(bob, "A34", "seen")) && (await reads(ann, "A33", "")),
  );
  await ann.screenshot({ path: `${SHOTS}/after.png` });
  await close(ann);
  await close(bob);

  // Closed in the middle of a word.
  await open(ann, "2-MergeCell.xlsx");
  await opened(ann);
  await press(ann, "Control+Home");
  await ann.keyboard.type("half a wor");
  await close(ann);
  await ann.getByRole("tab").first().waitFor({ state: "detached" });
  check(
    "closing while typing keeps what was typed",
    await until(async () => {
      const all =
        ((await part("2-MergeCell.xlsx", "xl/sharedStrings.xml")) ?? "") +
        ((await part("2-MergeCell.xlsx", "xl/worksheets/sheet1.xml")) ?? "");
      return all.includes("half a wor");
    }, 30_000),
  );

  // Without its row of headings a table could not be saved.
  await open(ann, "1-Book1.xlsx");
  await opened(ann);
  await goTo(ann, "C21");
  const refused = ann.getByText("does not allow that change");
  await ann.getByRole("button", { name: "Rows and columns" }).click();
  await ann.getByRole("menuitem", { name: "Delete row" }).click();
  check(
    "a change the workbook does not allow is refused with the reason",
    await until(() => refused.isVisible(), 10_000),
    (await refused.innerText().catch(() => "")).replaceAll("\n", " "),
  );
  await ann.screenshot({ path: `${SHOTS}/refused.png` });
  await close(ann);

  await open(ann, "big.xlsx");
  await opened(ann);
  await ann.waitForTimeout(500);
  const longest = await canvas(ann).evaluate(async (el) => {
    const scroller = el.parentElement.parentElement;
    let last = performance.now();
    let longest = 0;
    for (let step = 0; step < 150; step += 1) {
      scroller.scrollTop += step < 100 ? 90 : 9_000;
      await new Promise((done) => requestAnimationFrame(done));
      const now = performance.now();
      longest = Math.max(longest, now - last);
      last = now;
    }
    return Math.round(longest);
  });
  check(
    "a sheet of 50,000 rows scrolls without freezing",
    longest < 200,
    `longest frame ${longest} ms`,
  );
  await press(ann, "Control+Home", "Control+ArrowDown");
  check(
    "and its last row is one key away",
    await until(async () => (await place(ann)) === "A50000"),
  );
  await ann.screenshot({ path: `${SHOTS}/big.png` });
  await close(ann);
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
