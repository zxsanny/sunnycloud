import type { Page } from '@playwright/test';
import { withHint } from './accounts';
import { settings } from './env';

/** Runs `act` with the mock provider answering as `subject` (its `login_hint`: a provider with no form reads it). */
export async function asSubject<T>(page: Page, subject: string, act: () => Promise<T>): Promise<T> {
  const authorize = (url: URL) => url.href.startsWith(`${settings.idpUrl}/authorize?`);
  await page
    .context()
    .route(authorize, (route) => route.continue({ url: withHint(route.request().url(), subject) }));
  try {
    return await act();
  } finally {
    await page.context().unroute(authorize);
  }
}
