/**
 * The browser half of a phone app's sign-in (decision D31). The app opens `/app-sign-in` with its challenge and state,
 * the server sends the browser to `/app-return` with a one-time code, and that page opens the app again. The code is
 * worth nothing without the verifier, which never leaves the app.
 */
export interface AppAttempt {
  client: 'android' | 'ios';
  challenge: string;
  state: string;
}

/** The private address of the app (decision D32). Installed apps know it: it never changes after the first release. */
const APP_ADDRESS = 'com.zxsanny.drive://auth';
const STORAGE_KEY = 'app-sign-in';
/** The base64url SHA-256 of the verifier. */
const CHALLENGE = /^[A-Za-z0-9_-]{43}$/;
const STATE = /^[A-Za-z0-9_-]{22,128}$/;

export const APP_SIGN_IN_PATH = '/app-sign-in';
export const APP_RETURN_PATH = '/app-return';

function checked(client: unknown, challenge: unknown, state: unknown): AppAttempt | null {
  if (client !== 'android' && client !== 'ios') return null;
  if (typeof challenge !== 'string' || !CHALLENGE.test(challenge)) return null;
  if (typeof state !== 'string' || !STATE.test(state)) return null;
  return { client, challenge, state };
}

/** The attempt in the address the app opened; null when a part is missing or malformed. */
export function readAppAttempt(query: URLSearchParams): AppAttempt | null {
  return checked(query.get('client'), query.get('code_challenge'), query.get('state'));
}

/** Kept for this tab only, because the way leads over the provider's pages. It holds no secret. */
export function keepAppAttempt(attempt: AppAttempt) {
  sessionStorage.setItem(STORAGE_KEY, JSON.stringify(attempt));
}

export function keptAppAttempt(): AppAttempt | null {
  const stored = sessionStorage.getItem(STORAGE_KEY);
  if (stored === null) return null;
  const { client, challenge, state } = JSON.parse(stored) as Record<string, unknown>;
  return checked(client, challenge, state);
}

export function forgetAppAttempt() {
  sessionStorage.removeItem(STORAGE_KEY);
}

/** The address that opens the app signed in. */
export function appAddress(attempt: AppAttempt, code: string): string {
  return `${APP_ADDRESS}?${new URLSearchParams({ code, state: attempt.state })}`;
}

/** The address that opens the app without a sign-in, with the error name of RFC 6749. */
export function appAddressOfCancel(attempt: AppAttempt): string {
  return `${APP_ADDRESS}?${new URLSearchParams({ error: 'access_denied', state: attempt.state })}`;
}
