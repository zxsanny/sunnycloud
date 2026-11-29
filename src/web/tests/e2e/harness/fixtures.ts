import { readFileSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { test as base, type Download, type Page } from '@playwright/test';
import {
  createInvite,
  freshSubject,
  listedAccounts,
  purgeAccount,
  purgeActiveExcept,
  signInByInvite,
  type Ctl,
} from './accounts';
import { Collectors } from './collectors';
import { createCtl } from './ctl.mjs';
import { settings, STATE_FILE, webDir, type HarnessState } from './env';
import { FaultRule, type Problem, type RuleMatch } from './faults';
import { heapSource, type HeapSource } from './heap';
import { serveProbes } from './probes';

/** One test's account: a fresh identity of the mock provider and an invite of the first admin. */
export interface Account {
  readonly subject: string;
  readonly invite: string;
  /** Set once `signIn` succeeded. */
  id: string | null;
  /** Signs `page` in by the invite through the mock provider; returns the account id. */
  signIn(page: Page): Promise<string>;
}

export interface Downloads {
  readonly dir: string;
  /** Saves a download of the page into this test's folder; returns the saved path. */
  save(download: Download): Promise<string>;
}

export interface Faults {
  answer(
    match: RuleMatch,
    problem: Problem,
    headers?: Record<string, string>,
    times?: number,
  ): Promise<FaultRule>;
  dropAfterSend(match: RuleMatch, times?: number): Promise<FaultRule>;
}

interface WorkerFixtures {
  harness: { ctl: Ctl; state: HarnessState };
}

interface TestFixtures {
  engine: string;
  logs: Collectors;
  account: Account;
  downloads: Downloads;
  faults: Faults;
  probes: () => Promise<void>;
  heap: () => Promise<HeapSource | null>;
}

/**
 * The fixtures of the web suites (16 tests.md "Setup", "Teardown", "Isolation"): a fresh browser context per test
 * (Playwright's own), its page-side logs attached before the first page, an account per test made by invite and
 * signed in through the mock provider, the operator's purge of that account and the deletion of its downloads at the
 * end of the test, fault rules on the page, probe pages and the heap source of the engine.
 */
export const test = base.extend<TestFixtures, WorkerFixtures>({
  harness: [
    // eslint-disable-next-line no-empty-pattern -- Playwright reads a fixture's dependencies from this pattern
    async ({}, use) => {
      const state = JSON.parse(readFileSync(join(webDir(), STATE_FILE), 'utf8')) as HarnessState;
      await use({ ctl: createCtl(), state });
    },
    { scope: 'worker' },
  ],
  // eslint-disable-next-line no-empty-pattern -- Playwright reads a fixture's dependencies from this pattern
  engine: async ({}, use, testInfo) => {
    await use(testInfo.project.name);
  },
  logs: async ({ context }, use) => {
    await use(await Collectors.attach(context));
  },
  page: async ({ page, logs, engine }, use) => {
    if (engine === 'chromium') await logs.recordSentHeaders(page);
    await use(page);
  },
  account: async ({ harness, engine, logs }, use) => {
    const account: Account = {
      subject: freshSubject(engine),
      invite: await createInvite(harness.ctl, harness.state.adminId),
      id: null,
      async signIn(page: Page) {
        const before = new Set(await listedAccounts(harness.ctl));
        try {
          account.id = await signInByInvite(page, account.invite, account.subject);
        } catch (error) {
          // The invite may have made the account before a later step failed: purge whatever is new.
          await purgeActiveExcept(harness.ctl, before);
          throw error;
        }
        logs.markSignedIn();
        return account.id;
      },
    };
    await use(account);
    if (account.id !== null) await purgeAccount(harness.ctl, account.id);
  },
  // eslint-disable-next-line no-empty-pattern -- Playwright reads a fixture's dependencies from this pattern
  downloads: async ({}, use, testInfo) => {
    const dir = webDir('downloads', `${testInfo.project.name}-${testInfo.testId}`);
    await use({
      dir,
      async save(download: Download) {
        const path = join(dir, download.suggestedFilename());
        await download.saveAs(path);
        return path;
      },
    });
    rmSync(dir, { recursive: true, force: true });
  },
  faults: async ({ page }, use) => {
    await use({
      answer: (match, problem, headers, times) =>
        FaultRule.answer(page, match, problem, headers, times),
      dropAfterSend: (match, times) => FaultRule.dropAfterSend(page, match, times),
    });
  },
  probes: async ({ context, harness }, use) => {
    await use(() => serveProbes(context, harness.state.csp));
  },
  heap: async ({ page, engine }, use) => {
    await use(() => heapSource(page, engine));
  },
});

export { expect } from '@playwright/test';

export const origin = new URL(settings.baseUrl).origin;
