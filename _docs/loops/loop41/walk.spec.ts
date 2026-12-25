import { execFileSync } from "node:child_process";
import { expect, test, type Page } from "@playwright/test";
import { readAcceptanceEnv, setupToken } from "../support/env.ts";
import { filesPage, mockIdpUser, signInAlice } from "../support/session.ts";
// The stack runs with SUNNYCLOUD_OIDC_SIGN_IN_CHECK=on, SIGN_IN_CHECK_INTERVAL=10s, IDENTITY_JANITOR_INTERVAL=5s,
// PROVIDER_TIMEOUT=2s. IDP_UNIT is the systemd user unit of the mock provider.
const SHOTS = process.env.E2E_SHOTS ?? "/tmp";
const CHECKED = 40_000;
const env = readAcceptanceEnv();
const status = (page: Page, path: string) => page.evaluate(async (p) => (await fetch(`/api/v1${p}`)).status, path);
const call = (page: Page, method: string, path: string, body?: unknown) =>
  page.evaluate(async ([m, p, b]) => {
    const r = await fetch(`/api/v1${p}`, { method: m as string, headers: b ? { "content-type": "application/json" } : {}, body: b ? JSON.stringify(b) : undefined });
    const t = await r.text();
    if (!r.ok) throw new Error(`${m} ${p}: ${r.status} ${t}`);
    return t ? JSON.parse(t) : null;
  }, [method, path, body] as const);
const company = async (user: string, removed: boolean) => {
  const r = await fetch(`${env.ACC_ISSUER}/__control/removed`, { method: "POST", body: JSON.stringify({ user, removed }) });
  if (!r.ok) throw new Error(`mock company: ${r.status}`);
};

test("loop 41: a person removed at the company is signed out", async ({ browser }) => {
  test.setTimeout(400_000);
  const alice = await (await browser.newContext()).newPage();
  const problems: string[] = [];
  alice.on("pageerror", (e) => problems.push(e.message));
  await alice.goto("/setup");
  await alice.getByLabel("Setup token").fill(await setupToken());
  await alice.getByRole("button", { name: "Continue" }).click();
  await alice.getByRole("button", { name: /OpenID Connect/ }).click();
  await expect(filesPage(alice)).toBeVisible();
  await mockIdpUser("bob");
  const bobContext = await browser.newContext();
  const bob = await signInAlice(bobContext);
  bob.on("pageerror", (e) => problems.push(e.message));
  const root = await call(bob, "GET", "/nodes/root");
  await bob.locator('input[type="file"]').first().setInputFiles({ name: "handover.txt", mimeType: "text/plain", buffer: Buffer.from("all yours") });
  const files = async () => (await call(bob, "GET", `/nodes/${root.node_id}/children`)).items;
  await expect.poll(async () => (await files()).length, { timeout: 30_000 }).toBe(1);
  const link = await call(bob, "POST", "/shares", { node_id: (await files())[0].node_id });
  const token = link.token ?? new URL(link.url).pathname.split("/").pop();
  const row = alice.getByRole("row").filter({ hasText: "Bob Builder" });
  const said = async () => {
    await alice.goto("/admin?tab=users");
    return row.getByTestId("sign-in-check").textContent();
  };

  await test.step("1 the admin page says Google-like provider confirmed Bob, and he stays in through several checks", async () => {
    expect(await said()).toMatch(/^Confirmed /);
    await alice.waitForTimeout(20_000);
    expect(await status(bob, "/accounts/me")).toBe(200);
    console.log("CHECK 1 PASS");
  });
  await test.step("2 the company removes Bob: signed out by itself, Alice is not", async () => {
    await company("bob", true);
    const from = Date.now();
    await expect.poll(() => status(bob, "/accounts/me"), { timeout: CHECKED, intervals: [500] }).toBe(401);
    console.log("signed out after", Math.round((Date.now() - from) / 1000), "s");
    expect(await status(alice, "/accounts/me")).toBe(200);
    await bob.goto("/");
    await expect(bob.getByRole("button", { name: /OpenID Connect/ })).toBeVisible();
    await bob.screenshot({ path: `${SHOTS}/walk41-bob.png` });
    console.log("CHECK 2 PASS");
  });
  await test.step("3 the admin sees the refusal; the account is active and Bob's public link still opens", async () => {
    expect(await said()).toMatch(/^Refused by the provider /);
    await expect(row).toContainText("Active");
    await alice.screenshot({ path: `${SHOTS}/walk41-admin.png` });
    const visitor = await (await browser.newContext()).newPage();
    await visitor.goto("/login");
    expect(await status(visitor, `/public-shares/${token}`)).toBe(200);
    console.log("CHECK 3 PASS");
  });
  await test.step("4 'Let back in' forgets the refusal; Bob signs in once the company has him again", async () => {
    await row.getByRole("button", { name: "Let back in" }).click();
    await expect(row.getByTestId("sign-in-check")).toHaveText("Not checked");
    expect(await said()).toBe("Not checked");
    await company("bob", false);
    await bob.goto("/login");
    await bob.getByRole("button", { name: /OpenID Connect/ }).click();
    await expect(filesPage(bob)).toBeVisible();
    expect(await said()).toMatch(/^Confirmed /);
    console.log("CHECK 4 PASS");
  });
  await test.step("5 the provider hangs: nobody is signed out", async () => {
    execFileSync("systemctl", ["--user", "freeze", process.env.IDP_UNIT!]);
    try {
      await alice.waitForTimeout(25_000);
      expect([await status(bob, "/accounts/me"), await status(alice, "/accounts/me")]).toEqual([200, 200]);
    } finally {
      execFileSync("systemctl", ["--user", "thaw", process.env.IDP_UNIT!]);
    }
    console.log("CHECK 5 PASS");
  });
  expect(problems).toEqual([]);
});
