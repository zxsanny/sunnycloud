import { expect, test, type Page } from "@playwright/test";
import { readAcceptanceEnv, setupToken } from "../support/env.ts";
import { filesPage, inviteToken, mockIdpUser, signInAlice } from "../support/session.ts";
const SHOTS = process.env.E2E_SHOTS ?? "/tmp";
const origin = readAcceptanceEnv().ACC_ORIGIN;
const tiles = (page: Page) => page.getByRole("rowgroup", { name: "Folders" }).getByRole("row");
const call = (page: Page, method: string, path: string, body?: unknown) =>
  page.evaluate(async ([m, p, b]) => {
    const r = await fetch(`/api/v1${p}`, { method: m as string, headers: b ? { "content-type": "application/json" } : {}, body: b ? JSON.stringify(b) : undefined });
    const t = await r.text();
    if (!r.ok) throw new Error(`${m} ${p}: ${r.status} ${t}`);
    return t ? JSON.parse(t) : null;
  }, [method, path, body] as const);

test("loop 40: the folders of the photo grid on the real server", async ({ browser }) => {
  test.setTimeout(400_000);
  const ctx = await browser.newContext();
  const page = await ctx.newPage();
  const problems: string[] = [];
  page.on("pageerror", (e) => problems.push(e.message));
  await page.goto("/setup");
  await page.getByLabel("Setup token").fill(await setupToken());
  await page.getByRole("button", { name: "Continue" }).click();
  await page.getByRole("button", { name: /OpenID Connect/ }).click();
  await expect(filesPage(page)).toBeVisible();
  const root = await call(page, "GET", "/nodes/root");
  const album = await call(page, "POST", "/nodes", { parent_id: root.node_id, name: "album" });
  for (const name of ["alpha", "zulu"]) await call(page, "POST", "/nodes", { parent_id: album.node_id, name });
  await page.goto(`/folders/${album.node_id}`);
  await page.getByRole("button", { name: "Photo grid" }).click();
  await page.locator('input[type="file"]').first().setInputFiles(
    Array.from({ length: 1000 }, (_, i) => ({ name: `f-${String(i).padStart(4, "0")}.bin`, mimeType: "application/octet-stream", buffer: Buffer.from(`file ${i}`) })));
  await expect.poll(async () => (await call(page, "GET", `/nodes/${album.node_id}/children?limit=1000&after=f-0990.bin`)).items.length, { timeout: 240_000, intervals: [2000] }).toBe(10);

  await test.step("1 both folders on top before scrolling, one folder request per listing", async () => {
    const asked: string[] = [];
    const note = (r: { url(): string }) => r.url().includes("/children") && asked.push(new URL(r.url()).search);
    page.on("request", note);
    await page.reload();
    await expect(tiles(page)).toHaveText([/alpha/, /zulu/]);
    // The page reads its first page twice: on opening, and again once the live channel says Hello.
    await expect(page.getByText("Live", { exact: true })).toBeVisible();
    await page.waitForTimeout(2000);
    page.off("request", note);
    const folders = asked.filter((q) => q.includes("kind=folder")).length;
    const listings = asked.filter((q) => !q.includes("after=")).length;
    expect(folders).toBeGreaterThan(0);
    expect(folders).toBeLessThanOrEqual(listings);
    await page.screenshot({ path: `${SHOTS}/walk-1.png` });
    console.log("CHECK 1 PASS", asked.join(" "));
  });
  await test.step("2 scrolling to the end adds no folder", async () => {
    await expect(async () => {
      await page.mouse.move(640, 400);
      await page.mouse.wheel(0, 20_000);
      await expect(page.getByRole("row", { name: "f-0999.bin" })).toBeVisible({ timeout: 300 });
    }).toPass({ timeout: 60_000 });
    // The grid drops the rows out of sight: back to the top to count the folders.
    await page.evaluate(() => window.scrollTo(0, 0));
    await expect(tiles(page)).toHaveText([/alpha/, /zulu/]);
    await page.reload();
    await expect(tiles(page)).toHaveCount(2);
    console.log("CHECK 2 PASS");
  });
  await test.step("3 another device adds, renames, deletes a folder", async () => {
    const other = await signInAlice(await browser.newContext());
    const made = await call(other, "POST", "/nodes", { parent_id: album.node_id, name: "yak" });
    await expect(tiles(page)).toHaveText([/alpha/, /yak/, /zulu/]);
    await call(other, "PATCH", `/nodes/${made.node_id}`, { name: "beta" });
    await expect(tiles(page)).toHaveText([/alpha/, /beta/, /zulu/]);
    await call(other, "DELETE", `/nodes/${made.node_id}`);
    await expect(tiles(page)).toHaveText([/alpha/, /zulu/]);
    console.log("CHECK 3 PASS");
  });
  await test.step("4 the list keeps its order by name and asks for no folders", async () => {
    const asked: string[] = [];
    page.on("request", (r) => r.url().includes("kind=folder") && asked.push(r.url()));
    await page.getByRole("button", { name: /List/ }).first().click();
    await page.reload();
    await expect(page.getByRole("row", { name: "f-0000.bin" }).or(page.getByTitle("f-0000.bin", { exact: true })).first()).toBeVisible();
    await expect(page.getByTitle("zulu", { exact: true })).toHaveCount(0);
    expect(asked).toEqual([]);
    await page.getByRole("button", { name: "Photo grid" }).click();
    await expect(tiles(page)).toHaveText([/alpha/, /zulu/]);
    console.log("CHECK 4 PASS");
  });
  await test.step("5 a wrong kind is refused", async () => {
    const status = await page.evaluate(async (id) => (await fetch(`/api/v1/nodes/${id}/children?kind=file`)).status, album.node_id);
    expect(status).toBe(400);
    console.log("CHECK 5 PASS");
  });
  await test.step("6 a person it is shared with sees the same", async () => {
    const me = await call(page, "GET", "/accounts/me");
    const token = await inviteToken(me.id);
    await mockIdpUser("bob");
    const bobCtx = await browser.newContext();
    const bob = await bobCtx.newPage();
    await bob.goto(`${origin}/invite#${token}`);
    const button = bob.getByRole("button", { name: /OpenID Connect/ });
    await button.click();
    await expect(filesPage(bob)).toBeVisible();
    const bobId = (await call(bob, "GET", "/accounts/me")).id;
    await mockIdpUser("alice");
    await call(page, "PUT", `/nodes/${album.node_id}/members/${bobId}`, { role: "viewer" });
    const got = await call(bob, "GET", "/received-shares");
    const share = got.items[0];
    await bob.goto(`/shared/${share.share_id ?? share.id}/${album.node_id}`);
    await bob.getByRole("button", { name: "Photo grid" }).click();
    await expect(tiles(bob)).toHaveText([/alpha/, /zulu/]);
    await bob.screenshot({ path: `${SHOTS}/walk-6.png` });
    console.log("CHECK 6 PASS");
  });
  expect(problems).toEqual([]);
});
