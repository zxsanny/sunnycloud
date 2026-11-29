import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import type { Page } from '@playwright/test';
import { expect } from '@playwright/test';
import { bootstrapAdmin, restoreGolden, withHint, type Ctl } from './accounts';
import { settings, STATE_FILE, webDir, type HarnessState } from './env';

/** A 1x1 PNG, so the image viewer has an image to open. */
export const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==',
  'base64',
);

/**
 * The computed value of a design token as a property of a probe element (for a color: `rgb(...)`), so it compares
 * with another element's computed value. The probe is styled through the CSSOM (which the policy allows) and
 * removed at once, so no `[style]` element stays in the page.
 */
export async function tokenValue(page: Page, token: string, property = 'color'): Promise<string> {
  return page.evaluate(
    ([name, prop]) => {
      const probe = document.createElement('span');
      probe.style.setProperty(prop as string, `var(${name})`);
      document.body.append(probe);
      const value = getComputedStyle(probe).getPropertyValue(prop as string);
      probe.remove();
      return value;
    },
    [token, property],
  );
}

export interface InlineAudit {
  styled: string[];
  styleElements: number;
  inlineScripts: number;
  handlers: string[];
}

/** What of the page is inline: elements with a `style` attribute, `<style>`, scripts without `src`, `on*` attributes. */
export async function inlineAudit(page: Page): Promise<InlineAudit> {
  return page.evaluate(() => {
    const describe = (el: Element) => `${el.tagName.toLowerCase()}${el.id ? `#${el.id}` : ''}`;
    const all = [...document.querySelectorAll('*')];
    return {
      styled: all.filter((el) => el.hasAttribute('style')).map(describe),
      styleElements: document.querySelectorAll('style').length,
      inlineScripts: [...document.querySelectorAll('script')].filter((s) => !s.hasAttribute('src'))
        .length,
      handlers: all.flatMap((el) =>
        [...el.attributes]
          .filter((a) => a.name.startsWith('on'))
          .map((a) => `${describe(el)}[${a.name}]`),
      ),
    };
  });
}

/** Waits until the page has nothing marked busy (skeletons, loading regions). */
export async function settled(page: Page): Promise<void> {
  await page.waitForLoadState('load');
  await expect.poll(() => page.locator('[aria-busy="true"]').count(), { timeout: 15_000 }).toBe(0);
}

/** The first admin (`alice` of the mock provider) signed in through the sign-in page. */
export async function signInAsAdmin(page: Page, subject = 'alice'): Promise<void> {
  const authorize = (url: URL) => url.href.startsWith(`${settings.idpUrl}/authorize?`);
  await page
    .context()
    .route(authorize, (route) => route.continue({ url: withHint(route.request().url(), subject) }));
  try {
    await page.goto('/login');
    await page
      .getByRole('region', { name: 'Sign-in options' })
      .getByRole('button', { name: /^Continue with/ })
      .first()
      .click();
    await page.waitForURL((url) => url.pathname === '/');
  } finally {
    await page.context().unroute(authorize);
  }
}

/**
 * After a case that restored the golden snapshot (no accounts): a new first admin, written to the worker's state
 * and to the state file (a restarted worker reads it), so the next cases' invites have their creator again.
 */
export async function rebootstrap(ctl: Ctl, state: HarnessState): Promise<void> {
  await restoreGolden(ctl);
  state.adminId = await bootstrapAdmin(ctl);
  writeFileSync(join(webDir(), STATE_FILE), JSON.stringify(state));
}

/** The box of the first match, or a failure naming the locator. */
export async function box(page: Page, selector: ReturnType<Page['locator']>) {
  const found = await selector.boundingBox();
  if (!found) throw new Error(`no box for ${String(selector)}`);
  return found;
}
