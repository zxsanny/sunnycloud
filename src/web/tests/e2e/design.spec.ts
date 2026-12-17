// AZ-3956 (design system) browser cases on the web harness, part 1: themes (AC-2), fonts (AC-3), no inline style or
// script (AC-4) and interaction states (AC-6), in Chromium and Firefox against the api image's bundle behind the
// release Caddyfile. Every case fails on a CSP violation (afterEach). Part 2 (AC-7, AC-8) is design-shell.spec.ts.
import type { Page } from '@playwright/test';
import {
  createFolderInUi,
  entry,
  filesRegion,
  folderLoaded,
  openFilesPage,
  openRowMenu,
  uploadInUi,
} from './harness/app';
import { restoreGolden } from './harness/accounts';
import { Collectors } from './harness/collectors';
import {
  inlineAudit,
  PNG,
  rebootstrap,
  settled,
  signInAsAdmin,
  tokenValue,
} from './harness/design';
import { expect, origin, test } from './harness/fixtures';

const LIGHT_PAGE = 'rgb(233, 236, 240)';
const DARK_PAGE = 'rgb(22, 24, 27)';

test.afterEach(async ({ logs }) => {
  expect(logs.csp, 'securitypolicyviolation events').toEqual([]);
});

/**
 * The page background as drawn: the body's when it has one, else the root element's (the canvas). The bundle gives
 * `html` the page token and leaves `body` transparent, which draws the same.
 */
function bodyBackground(page: Page): Promise<string> {
  return page.evaluate(() => {
    const body = getComputedStyle(document.body).backgroundColor;
    return body === 'rgba(0, 0, 0, 0)'
      ? getComputedStyle(document.documentElement).backgroundColor
      : body;
  });
}

async function openAccountMenu(page: Page): Promise<void> {
  await page.getByRole('button', { name: /^Account menu for / }).click();
}

async function pickTheme(page: Page, name: string): Promise<void> {
  await openAccountMenu(page);
  await page.getByRole('group', { name: 'Theme' }).getByRole('button', { name }).click();
}

test.describe('AC-2 themes', () => {
  test('AC-2 (a) the page follows the OS scheme with no data-theme', async ({ page, account }) => {
    // Arrange
    await page.emulateMedia({ colorScheme: 'light' });
    await account.signIn(page);

    // Act
    await openFilesPage(page);
    const light = await bodyBackground(page);
    await page.emulateMedia({ colorScheme: 'dark' });
    const dark = await bodyBackground(page);

    // Assert
    expect([light, dark]).toEqual([LIGHT_PAGE, DARK_PAGE]);
    expect(await page.locator('html').getAttribute('data-theme')).toBeNull();
  });

  test('AC-2 (b) a dark choice is stored and kept over an OS light reload; "Match" removes it', async ({
    page,
    account,
  }) => {
    // Arrange
    await page.emulateMedia({ colorScheme: 'light' });
    await account.signIn(page);
    await openFilesPage(page);

    // Act
    await pickTheme(page, 'Dark theme');
    const stored = await page.evaluate(() => localStorage.getItem('sunnycloud.theme'));
    await page.reload();
    await folderLoaded(page);
    const kept = await page.locator('html').getAttribute('data-theme');
    await pickTheme(page, 'Match the system theme');

    // Assert
    expect([stored, kept]).toEqual(['dark', 'dark']);
    await expect(page.locator('html')).not.toHaveAttribute('data-theme');
  });

  test('AC-2 (c) with storage throwing the page renders, follows the OS, and a choice still applies', async ({
    page,
    account,
    logs,
  }) => {
    // Arrange
    await page.addInitScript(() => {
      const refuse = () => {
        throw new DOMException('storage blocked by the test', 'SecurityError');
      };
      Storage.prototype.getItem = refuse;
      Storage.prototype.setItem = refuse;
    });
    await page.emulateMedia({ colorScheme: 'dark' });
    await account.signIn(page);

    // Act
    await openFilesPage(page);
    const followed = await bodyBackground(page);
    await pickTheme(page, 'Dark theme');

    // Assert
    expect(followed).toBe(DARK_PAGE);
    await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
    expect(logs.pageErrors).toEqual([]);
  });
});

test.describe('AC-3 fonts', () => {
  test('AC-3 (a) Manrope and JetBrains Mono come from the origin and are usable', async ({
    page,
    account,
    logs,
  }) => {
    // Arrange
    await account.signIn(page);

    // Act
    await openFilesPage(page);
    const ready = await page.evaluate(async () => {
      await document.fonts.load('16px Manrope');
      await document.fonts.load('14px "JetBrains Mono"');
      await document.fonts.ready;
      return [document.fonts.check('16px Manrope'), document.fonts.check('14px "JetBrains Mono"')];
    });

    // Assert
    const fonts = logs.net.filter((e) => e.request.resourceType() === 'font');
    expect(
      fonts.every((e) => e.url.origin === origin),
      fonts.map((e) => e.url.href).join(' '),
    ).toBe(true);
    expect(fonts.some((e) => /\/manrope-[^/]*\.woff2$/.test(e.url.pathname))).toBe(true);
    expect(fonts.some((e) => /\/jetbrains-mono-[^/]*\.woff2$/.test(e.url.pathname))).toBe(true);
    expect(ready).toEqual([true, true]);
    expect(
      logs.foreignHosts(origin).filter((h) => h !== new URL('http://idp.test:9000').host),
    ).toEqual([]);
  });

  test('AC-3 (b) with the font files refused the page renders and keeps Manrope first', async ({
    page,
    account,
    logs,
  }) => {
    // Arrange
    await account.signIn(page);
    await page.route('**/*.woff2', (route) => route.abort());

    // Act
    await openFilesPage(page);
    const family = await page.evaluate(() => getComputedStyle(document.body).fontFamily);

    // Assert
    expect(family).toMatch(/^"?Manrope/);
    expect(logs.pageErrors).toEqual([]);
  });
});

/** The routes of AC-4 for a signed-in admin with a folder, an image in it and a share link of that image. */
async function adminRoutes(
  page: Page,
): Promise<{ folderPath: string; image: string; shareUrl: string }> {
  await signInAsAdmin(page);
  await openFilesPage(page);
  const folder = `design-${Date.now()}`;
  await createFolderInUi(page, folder);
  await entry(page, folder).click();
  await folderLoaded(page);
  const folderPath = new URL(page.url()).pathname;
  const image = 'design-dot.png';
  await uploadInUi(page, image, PNG);
  // A viewable image's name is a button that opens the viewer once its thumbnail state is known.
  await expect(filesRegion(page).getByRole('button', { name: image, exact: true })).toBeVisible({
    timeout: 30_000,
  });
  await (await openRowMenu(page, image)).getByRole('menuitem', { name: 'Share…' }).click();
  const dialog = page.getByRole('dialog', { name: /^Share / });
  await dialog.getByRole('button', { name: 'Create link' }).click();
  await expect(dialog.getByRole('heading', { name: 'Link created' })).toBeVisible();
  const shareUrl = ((await dialog.locator('#share-url').textContent()) ?? '').trim();
  await dialog.getByRole('button', { name: 'Done' }).click();
  return { folderPath, image, shareUrl };
}

async function auditAt(page: Page, label: string, problems: string[]): Promise<void> {
  await settled(page);
  const audit = await inlineAudit(page);
  const found = [
    ...audit.styled.map((s) => `[style] ${s}`),
    ...(audit.styleElements ? [`${audit.styleElements} <style>`] : []),
    ...(audit.inlineScripts ? [`${audit.inlineScripts} inline <script>`] : []),
    ...audit.handlers,
  ];
  for (const item of found) problems.push(`${label}: ${item}`);
}

test('AC-4 no inline style, script or handler on any route, both themes and at 375 px', async ({
  page,
  browser,
}) => {
  test.setTimeout(300_000);
  // Arrange
  const { folderPath, image, shareUrl } = await adminRoutes(page);
  const signedIn = [
    '/',
    folderPath,
    '/account',
    ...['users', 'invites', 'quotas', 'health'].map((t) => `/admin?tab=${t}`),
    '/device',
    '/vault',
    '/no/such/route',
  ];
  const anonymous = await browser.newContext();
  const anonymousLogs = await Collectors.attach(anonymous);
  const visitor = await anonymous.newPage();
  const problems: string[] = [];

  // Act
  for (const scheme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme: scheme });
    await visitor.emulateMedia({ colorScheme: scheme });
    for (const path of signedIn) {
      await page.goto(path);
      await auditAt(page, `${scheme} ${path}`, problems);
    }
    await page.goto(folderPath);
    await folderLoaded(page);
    await (await openRowMenu(page, image)).getByRole('menuitem', { name: 'Share…' }).click();
    await auditAt(page, `${scheme} share dialog`, problems);
    await page.keyboard.press('Escape');
    await filesRegion(page).getByRole('button', { name: image, exact: true }).click();
    await expect(page.getByRole('dialog', { name: image })).toBeVisible();
    await auditAt(page, `${scheme} image viewer`, problems);
    await page.keyboard.press('Escape');
    for (const path of [
      '/login',
      '/setup',
      new URL(shareUrl).pathname,
      '/s/not-a-real-share-token-0000',
    ]) {
      await visitor.goto(path);
      await auditAt(visitor, `${scheme} anonymous ${path}`, problems);
    }
  }
  await page.setViewportSize({ width: 375, height: 812 });
  await page.goto('/');
  await page.getByRole('button', { name: 'Open navigation' }).click();
  await expect(page.getByRole('dialog', { name: 'Navigation' })).toBeVisible();
  await auditAt(page, '375 drawer', problems);
  await page.keyboard.press('Escape');
  await openAccountMenu(page);
  await auditAt(page, '375 account menu', problems);
  await anonymous.close();

  // Assert
  expect(problems).toEqual([]);
  expect(anonymousLogs.csp).toEqual([]);
});

test.describe('AC-6 interaction states', () => {
  test('AC-6 (a) every focused element on /, /account and /admin shows the 2 px focus ring', async ({
    page,
  }) => {
    // Arrange
    await signInAsAdmin(page);
    const ring = await tokenValue(page, '--focus-ring');
    const wrong: string[] = [];

    // Act
    for (const path of ['/', '/account', '/admin']) {
      await page.goto(path);
      await settled(page);
      for (let step = 0; step < 30; step += 1) {
        await page.keyboard.press('Tab');
        const seen = await page.evaluate(async () => {
          const el = document.activeElement;
          if (!el || el === document.body) return null;
          // Buttons transition their colors (outline-color among them, 150 ms): read the ring once it has landed.
          await Promise.all(el.getAnimations().map((a) => a.finished));
          const s = getComputedStyle(el);
          return {
            what: `${el.tagName} ${el.getAttribute('aria-label') ?? el.textContent?.trim().slice(0, 30)}`,
            style: s.outlineStyle,
            width: s.outlineWidth,
            offset: s.outlineOffset,
            color: s.outlineColor,
          };
        });
        if (
          seen &&
          (seen.style !== 'solid' ||
            seen.width !== '2px' ||
            seen.offset !== '2px' ||
            seen.color !== ring)
        )
          wrong.push(
            `${path} ${seen.what}: ${seen.style} ${seen.width} ${seen.offset} ${seen.color}`,
          );
      }
    }

    // Assert
    expect(wrong).toEqual([]);
  });

  test('AC-6 (b) the share dialog keeps the focus, survives a scrim click, and Escape returns it', async ({
    page,
    account,
  }) => {
    // Arrange
    await account.signIn(page);
    await openFilesPage(page);
    await uploadInUi(page, 'focus.txt', Buffer.from('focus\n'));
    const opener = filesRegion(page).getByRole('button', { name: 'Actions for focus.txt' });
    await opener.click();
    await page
      .getByRole('menu', { name: 'Actions for focus.txt' })
      .getByRole('menuitem', { name: 'Share…' })
      .click();
    const dialog = page.getByRole('dialog', { name: /^Share / });
    const inside = () => dialog.evaluate((d) => d.contains(document.activeElement));

    // Act
    await expect(dialog.getByRole('button', { name: 'Close share dialog' })).toBeFocused();
    const stayed: boolean[] = [];
    for (let i = 0; i < 20; i += 1) {
      await page.keyboard.press('Tab');
      stayed.push(await inside());
    }
    await page.mouse.click(4, 4);
    await page.keyboard.press('Tab');
    const afterScrim = await inside();
    await page.keyboard.press('Escape');

    // Assert
    expect(stayed.every(Boolean)).toBe(true);
    expect(afterScrim).toBe(true);
    await expect(dialog).toBeHidden();
    await expect(opener).toBeFocused();
  });

  test('AC-6 (c) the loading skeleton stops pulsing with reduced motion', async ({
    page,
    account,
  }) => {
    // Arrange: the listing is held unanswered until the end of the case.
    await account.signIn(page);
    let release = () => {};
    const held = new Promise<void>((resolve) => (release = resolve));
    await page.route(/\/api\/v1\/nodes\/[^/]+\/children/, async (route) => {
      await held;
      await route.continue();
    });
    const pulse = () =>
      page
        .locator('[aria-hidden="true"].animate-pulse-soft')
        .first()
        .evaluate((el) => getComputedStyle(el).animationName);

    // Act
    await page.goto('/');
    const moving = await pulse();
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const still = await pulse();
    release();

    // Assert
    expect([moving, still]).toEqual(['pulse-soft', 'none']);
  });

  test('AC-6 (d) a disabled button looks disabled and says why', async ({ page, account }) => {
    // Arrange
    await account.signIn(page);
    await openFilesPage(page);
    await uploadInUi(page, 'no-password.txt', Buffer.from('x\n'));
    await (
      await openRowMenu(page, 'no-password.txt')
    )
      .getByRole('menuitem', { name: 'Share…' })
      .click();
    const dialog = page.getByRole('dialog', { name: /^Share / });
    await dialog.getByRole('switch', { name: 'Require a password' }).click();
    const action = dialog.getByRole('button', { name: 'Create link' });
    const sunken = await tokenValue(page, '--bg-sunken', 'background-color');

    // Act
    const seen = await action.evaluate((el) => {
      const s = getComputedStyle(el);
      return {
        opacity: s.opacity,
        background: s.backgroundColor,
        cursor: s.cursor,
        title: el.getAttribute('title'),
      };
    });

    // Assert
    await expect(action).toBeDisabled();
    expect(seen).toEqual({
      opacity: '1',
      background: sunken,
      cursor: 'not-allowed',
      title: 'Enter a password, or turn the option off.',
    });
  });

  test('AC-6 (e) group X: a bad setup token marks the field invalid with a linked message and icon', async ({
    page,
    harness,
  }) => {
    test.setTimeout(180_000);
    // Arrange: an install without accounts (the golden snapshot); the first admin is made again afterwards.
    await restoreGolden(harness.ctl);
    try {
      const authorize = (url: URL) => url.href.startsWith('http://idp.test:9000/authorize?');
      await page
        .context()
        .route(authorize, (route) =>
          route.continue({ url: `${route.request().url()}&login_hint=w-setup-bad-token` }),
        );

      // Act
      await page.goto('/setup');
      // A token of the real shape that is not the server's: a real one with its last character changed.
      const real = await harness.ctl.operatorToken('admin', 'setup-token');
      const wrong = real.slice(0, -1) + (real.endsWith('A') ? 'B' : 'A');
      await page.getByLabel('Setup token').fill(wrong);
      await page.getByRole('button', { name: 'Continue' }).click();
      await page
        .getByRole('button', { name: /^Continue with/ })
        .first()
        .click();
      await page.waitForURL((url) => url.pathname === '/setup' && url.search.includes('error='), {
        timeout: 30_000,
      });
      const field = page.getByLabel('Setup token');
      const described = await field.getAttribute('aria-describedby');

      // Assert
      await expect(field).toHaveAttribute('aria-invalid', 'true');
      expect(described).toBeTruthy();
      const message = page.locator(`[id="${described!.split(' ')[0]}"]`);
      await expect(message).toContainText('This setup token is not valid.');
      expect(await message.locator('svg').count()).toBeGreaterThan(0);
    } finally {
      await rebootstrap(harness.ctl, harness.state);
    }
  });
});
