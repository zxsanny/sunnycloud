import { expect, test, type Page } from "@playwright/test";
import { setupToken } from "../support/env.ts";
import { filesPage, inviteToken, mockIdpUser, signInAlice } from "../support/session.ts";
const SHOTS = process.env.E2E_SHOTS ?? "/tmp";
const call = (page: Page, method: string, path: string, body?: unknown) =>
  page.evaluate(async ([m, p, b]) => {
    const r = await fetch(`/api/v1${p}`, { method: m as string, headers: b ? { "content-type": "application/json" } : {}, body: b ? JSON.stringify(b) : undefined });
    const t = await r.text();
    if (!r.ok) throw new Error(`${m} ${p}: ${r.status} ${t}`);
    return t ? JSON.parse(t) : null;
  }, [method, path, body] as const);

test("loop 42: activity for administrators, and a person deleted by name", async ({ browser }) => {
  test.setTimeout(240_000);
  const alice = await (await browser.newContext()).newPage();
  const problems: string[] = [];
  alice.on("pageerror", (e) => problems.push(e.message));
  await alice.goto("/setup");
  await alice.getByLabel("Setup token").fill(await setupToken());
  await alice.getByRole("button", { name: "Continue" }).click();
  await alice.getByRole("button", { name: /OpenID Connect/ }).click();
  await expect(filesPage(alice)).toBeVisible();
  const me = await call(alice, "GET", "/accounts/me");
  await inviteToken(me.id);
  await mockIdpUser("bob");
  const bob = await signInAlice(await browser.newContext());
  bob.on("pageerror", (e) => problems.push(e.message));
  const bobId = (await call(bob, "GET", "/accounts/me")).id;
  const root = await call(alice, "GET", "/nodes/root");
  await alice.locator('input[type="file"]').first().setInputFiles({ name: "Secret wedding plan.txt", mimeType: "text/plain", buffer: Buffer.from("a plan") });
  const files = async () => (await call(alice, "GET", `/nodes/${root.node_id}/children`)).items;
  await expect.poll(async () => (await files()).length, { timeout: 30_000 }).toBe(1);
  await call(alice, "POST", "/shares", { node_id: (await files())[0].node_id });
  const list = alice.getByRole("list", { name: "Activity, newest first" });
  const shows = (text: string) => expect(list.getByText(text, { exact: true }).first()).toBeVisible();

  await test.step("1 the Activity tab tells it in words and never the file's name", async () => {
    await alice.goto("/admin?tab=activity");
    await shows("Alice Admin created a public link");
    await shows("Bob Builder signed in");
    await shows("Alice Admin created an invite");
    expect(await alice.getByRole("tabpanel").textContent()).not.toContain("wedding");
    await expect(alice.getByText(/for the last \d+ days/)).toBeVisible();
    await alice.screenshot({ path: `${SHOTS}/walk42-activity.png`, fullPage: true });
    console.log("CHECK 1 PASS");
  });
  await test.step("2 the filters: a person, a kind, a day without entries", async () => {
    await alice.getByLabel("Person").selectOption(bobId);
    await shows("Bob Builder signed in");
    await expect(list.getByText(/^Alice Admin created/)).toHaveCount(0);
    await alice.getByLabel("Kind").selectOption("sharing");
    await expect(alice.getByText("Nothing matches these filters")).toBeVisible();
    await alice.getByRole("button", { name: "Clear filters" }).click();
    await shows("Alice Admin created a public link");
    await alice.getByLabel("To", { exact: true }).fill("2020-01-01");
    await expect(alice.getByText("Nothing matches these filters")).toBeVisible();
    console.log("CHECK 2 PASS");
  });
  await test.step("3 every person reads on their Account page what administrators see; the list itself is closed to them", async () => {
    await bob.goto("/account");
    await expect(bob.getByRole("heading", { name: "What administrators can see" })).toBeVisible();
    await expect(bob.getByText(/This record is kept for \d+ days/)).toBeVisible();
    await bob.screenshot({ path: `${SHOTS}/walk42-account.png`, fullPage: true });
    expect(await bob.evaluate(async () => (await fetch("/api/v1/admin/activity")).status)).toBe(403);
    console.log("CHECK 3 PASS");
  });
  await test.step("4 delete: not for oneself, only with the name typed; Bob is out within seconds", async () => {
    await alice.goto("/admin?tab=users");
    await expect(alice.getByRole("button", { name: "Delete Alice Admin" })).toHaveCount(0);
    await alice.getByRole("button", { name: "Delete Bob Builder" }).click();
    const dialog = alice.getByRole("dialog", { name: "Delete Bob Builder?" });
    const confirm = dialog.getByRole("button", { name: "Delete person" });
    await dialog.getByLabel("Type Bob Builder to confirm").fill("Bob");
    await expect(confirm).toBeDisabled();
    await dialog.getByLabel("Type Bob Builder to confirm").fill("Bob Builder");
    await alice.screenshot({ path: `${SHOTS}/walk42-delete.png` });
    await confirm.click();
    await expect(dialog).toHaveCount(0);
    await expect(alice.getByText("Removing data…")).toBeVisible();
    await expect.poll(() => bob.evaluate(async () => (await fetch("/api/v1/accounts/me")).status), { timeout: 30_000 }).toBe(401);
    console.log("CHECK 4 PASS");
  });
  await test.step("5 the deletion is in the activity", async () => {
    await alice.goto("/admin?tab=activity");
    await expect(list.getByText(/^Alice Admin deleted /).first()).toBeVisible();
    console.log("CHECK 5 PASS:", await list.getByText(/^Alice Admin deleted /).first().textContent());
  });
  expect(problems).toEqual([]);
});
