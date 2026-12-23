// Loop 27 smoke: the right-click menus of the Files page; two people, a real server. Env: WEB, ORIGIN, ISSUER, TOKEN
// (first-run setup token), WORK (a scratch folder), SHOTS.
import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium } = createRequire(process.env.WEB + "/package.json")(
  "@playwright/test",
);
const { ORIGIN, ISSUER, TOKEN, WORK, SHOTS } = process.env;
const TOTAL = 14;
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
const menuText = async (page) =>
  (await page.getByRole("menuitem").allInnerTexts())
    .map((t) => t.trim())
    .join(", ");
const blank = (page) => page.mouse.click(700, 840, { button: "right" });
async function saved(page, act) {
  const [file] = await Promise.all([page.waitForEvent("download"), act()]);
  const path = `${WORK}/${file.suggestedFilename()}`;
  await file.saveAs(path);
  return { name: file.suggestedFilename(), path };
}
const zipOf = (path) =>
  JSON.parse(
    execFileSync("python3", [
      "-I",
      "-c",
      "import json,sys,zipfile\nz=zipfile.ZipFile(sys.argv[1])\nassert z.testzip() is None\nprint(json.dumps({i.filename:i.file_size for i in z.infolist()}))",
      path,
    ]).toString(),
  );
async function make(page, kind, name) {
  await blank(page);
  await item(page, kind).click();
  await page.getByRole("dialog").getByRole("textbox").waitFor();
  await page.keyboard.type(name);
  await page.keyboard.press("Enter");
}
const access = (page, id) =>
  page.request
    .get(`${ORIGIN}/api/v1/nodes/${id}/members`)
    .then((r) => r.json())
    .then((a) => a.items.map((m) => m.role).join());
try {
  mkdirSync(WORK, { recursive: true });
  const owner = await person("alice", { setup_token: TOKEN });
  await owner.getByText("This folder is empty").waitFor();
  await blank(owner);
  const empty = await menuText(owner);
  await owner.screenshot({ path: `${SHOTS}/blank.png` });
  await owner.keyboard.press("Escape");
  check(
    "the empty space of an empty folder has the four new items",
    empty ===
      "New Text Document, New Docx Document, New Excel Document, New Folder",
    empty,
  );

  await make(owner, "New Docx Document", "Letter");
  await row(owner, "Letter.docx").waitFor();
  await make(owner, "New Excel Document", "Budget");
  await row(owner, "Budget.xlsx").waitFor();
  await make(owner, "New Text Document", "todo");
  await row(owner, "todo.txt").waitFor();
  await make(owner, "New Folder", "Trips");
  await row(owner, "Trips").waitFor();
  const chosen = await row(owner, "Trips").getAttribute("aria-selected");
  await owner.reload();
  await row(owner, "Letter.docx").waitFor();
  const rows = await owner
    .locator("[data-entry]")
    .evaluateAll((all) => all.map((r) => r.getAttribute("aria-label")).join());
  check(
    "all four are made, the newest is selected, and they are there after a reload",
    chosen === "true" && rows === "Budget.xlsx,Letter.docx,todo.txt,Trips",
    rows,
  );

  await row(owner, "todo.txt").dblclick();
  const editor = owner.getByRole("textbox").first();
  await editor.waitFor();
  check("the new text opens in the editor", true, "opened");
  await owner.getByRole("button", { name: /^Close/ }).first().click();

  await blank(owner);
  await item(owner, "New Docx Document").click();
  await owner.getByRole("dialog").getByRole("textbox").fill("letter.docx");
  await owner.keyboard.press("Enter");
  const refusal = await owner
    .getByText("already exists here")
    .waitFor()
    .then(() => true)
    .catch(() => false);
  await owner.getByRole("button", { name: "Cancel", exact: true }).click();
  check("a taken name is refused", refusal, refusal);

  await row(owner, "Trips").dblclick();
  await owner.waitForURL(/\/folders\//);
  const large = Buffer.alloc(9_000_000, 7);
  writeFileSync(`${WORK}/large.bin`, large);
  writeFileSync(`${WORK}/map.txt`, "SMOKE27");
  await owner
    .getByLabel("Choose files to upload")
    .setInputFiles([`${WORK}/large.bin`, `${WORK}/map.txt`]);
  await row(owner, "large.bin").waitFor();
  await row(owner, "map.txt").waitFor();
  await go(owner, "/");

  await row(owner, "todo.txt").click();
  await row(owner, "Letter.docx").click({ button: "right" });
  const alone = await menuText(owner);
  const picked = await owner
    .locator('[data-entry][aria-selected="true"]')
    .count();
  await owner.keyboard.press("Escape");
  check(
    "a right click on another entry is about that one",
    alone === "Open, Share…, Download" && picked === 1,
    `${alone}; selected ${picked}`,
  );

  await row(owner, "Letter.docx").click();
  await row(owner, "Trips").click({ modifiers: ["Control"] });
  await row(owner, "Trips").click({ button: "right" });
  const several = await menuText(owner);
  await owner.screenshot({ path: `${SHOTS}/several.png` });
  const zip = await saved(owner, () => item(owner, "Download 2 items").click());
  const inside = zipOf(zip.path);
  check(
    "a file and a folder come as one zip, checked by another program",
    /^sunnycloud .*\.zip$/.test(zip.name) &&
      inside["Trips/large.bin"] === 9_000_000 &&
      inside["Trips/map.txt"] === 7 &&
      inside["Letter.docx"] > 500 &&
      Object.keys(inside).length === 4,
    `${several}; ${JSON.stringify(inside)}`,
  );
  const good = await owner
    .getByText("Downloaded and checked in the browser.")
    .first()
    .waitFor()
    .then(() => true);
  check("the panel says that it was checked", good, good);

  await row(owner, "Letter.docx").click();
  await row(owner, "Letter.docx").click({ button: "right" });
  const one = await saved(owner, () => item(owner, "Download").click());
  const parts = zipOf(one.path);
  check(
    "one file comes as it is",
    one.name === "Letter.docx" && "word/document.xml" in parts,
    one.name,
  );

  const invite = await owner.request.post(`${ORIGIN}/api/v1/admin/invites`, {
    headers: { Origin: ORIGIN },
    data: { note: "smoke" },
  });
  const other = await person("bob", {
    invite_token: (await invite.json()).token,
  });
  await owner.keyboard.press("Escape");
  await row(owner, "Letter.docx").click();
  await row(owner, "Trips").click({ modifiers: ["Control"] });
  await row(owner, "Letter.docx").click({ button: "right" });
  await item(owner, "Share 2 items…").click();
  const dialog = owner.getByRole("dialog", { name: "Share 2 items" });
  await dialog.getByRole("button", { name: /^Share with/ }).first().click();
  await dialog.getByLabel(/^Access of/).waitFor();
  await owner.screenshot({ path: `${SHOTS}/share.png` });
  await owner.keyboard.press("Escape");
  const { node_id: root } = await (
    await owner.request.get(`${ORIGIN}/api/v1/nodes/root`)
  ).json();
  const { items } = await (
    await owner.request.get(`${ORIGIN}/api/v1/nodes/${root}/children`)
  ).json();
  const idOf = (name) => items.find((i) => i.name === name).node_id;
  const roles = [
    await access(owner, idOf("Letter.docx")),
    await access(owner, idOf("Trips")),
    await access(owner, idOf("todo.txt")),
  ];
  check(
    "one step shares both items and nothing else",
    roles.join("|") === "viewer|viewer|",
    roles.join("|"),
  );

  await go(other, "/shared");
  await other.getByRole("link", { name: "Trips" }).first().click();
  await row(other, "map.txt").waitFor();
  await row(other, "large.bin").click();
  await row(other, "map.txt").click({ modifiers: ["Control"] });
  await row(other, "map.txt").click({ button: "right" });
  const received = await menuText(other);
  const theirs = await saved(other, () =>
    item(other, "Download 2 items").click(),
  );
  const got = zipOf(theirs.path);
  check(
    "in a received folder: Open and Download, and the zip comes through the share",
    received === "Open, Download 2 items" && got["map.txt"] === 7,
    `${received}; ${JSON.stringify(got)}`,
  );
  await other.keyboard.press("Escape");
  await blank(other);
  await other.waitForTimeout(300);
  const viewer = await other.getByRole("menu").count();
  check("a person who may only view gets no new items", viewer === 0, viewer);

  await go(owner, "/");
  await row(owner, "todo.txt").click();
  await owner.keyboard.press("Shift+F10");
  await owner.getByRole("menu").waitFor();
  await owner.keyboard.press("Escape");
  await owner.keyboard.press("ArrowUp");
  const moved = await owner
    .locator('[data-entry][aria-selected="true"]')
    .getAttribute("aria-label");
  check(
    "the menu key opens it, and the list's keys work on after Escape",
    moved === "Letter.docx",
    moved,
  );

  await owner.getByRole("button", { name: "Photo grid" }).click();
  await owner.locator('[data-entry]:has-text("Trips")').click({
    button: "right",
  });
  const grid = await menuText(owner);
  await item(owner, "Open").click();
  await owner.waitForURL(/\/folders\//);
  check(
    "in the photo grid Open enters the folder",
    grid === "Open, Share…, Download",
    grid,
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
