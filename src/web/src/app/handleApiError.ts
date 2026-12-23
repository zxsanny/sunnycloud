import { api, isAppLevelError, type ApiError } from '$lib/api';
import { formatBytes } from '$lib/format';
import { notices } from '$lib/notices';
import { leaveBlocked, navigate, route } from '$lib/router';
import { isPublicPath } from './routes';

function sessionEnded() {
  // The sign-in, invite and setup pages work without a session and show their own state.
  if (isPublicPath(route.path)) return;
  // A page with unsaved work stays, or the work would be gone. The sign-in cookie is shared by all tabs.
  const stay = leaveBlocked();
  notices.show({
    key: 'session',
    variant: 'info',
    title: 'Your session ended.',
    text: stay ? 'Sign in again in another tab, then save here.' : 'Sign in again to continue.',
    dismissible: true,
  });
  if (stay) return;
  navigate(`/login?return=${encodeURIComponent(route.relative)}`, { replace: true });
}

function isSharePage(path: string): boolean {
  return path === '/s' || path.startsWith('/s/');
}

async function quotaReached() {
  const quota = await api.getAccountsMeQuota();
  if (quota.ok && quota.value.shared_free !== null) {
    notices.show({
      key: 'quota',
      variant: 'danger',
      title: 'The server has no space for this.',
      text: `${formatBytes(quota.value.shared_free)} is free for everyone. Delete files or ask your administrator for more space.`,
      dismissible: true,
    });
    return;
  }
  const numbers = quota.ok
    ? ` You use ${formatBytes(quota.value.used)} of ${formatBytes(quota.value.effective_limit)}.`
    : '';
  notices.show({
    key: 'quota',
    variant: 'danger',
    title: 'Storage quota reached.',
    text: `${numbers.trim()} Delete files or ask your administrator for more space.`.trim(),
    dismissible: true,
  });
}

/** The server's own words first (its upgrade text is not fixed yet, G-19), then what the user can do. */
function upgradeText(serverText: string | null): string {
  const reload = 'Reload the page to update the web app.';
  if (serverText === null) return reload;
  const sentence = /[.!?]$/.test(serverText) ? serverText : `${serverText}.`;
  return `${sentence} ${reload}`;
}

/** The one place where an API failure becomes a notice (contract api_client.md, mapping table). */
export function handleApiError(error: ApiError) {
  if (!isAppLevelError(error)) return;
  if (error.status === 401) {
    sessionEnded();
  } else if (error.status === 426) {
    notices.show({
      key: 'upgrade',
      variant: 'warning',
      title: 'A newer version of sunnycloud is required.',
      text: upgradeText(error.title),
      action: 'reload',
    });
  } else if (error.status === 429) {
    // The public share page shows its own countdown.
    if (isSharePage(route.path)) return;
    const seconds = error.retryAfterSeconds;
    notices.show({
      key: 'rate-limit',
      variant: 'warning',
      title: 'Too many requests.',
      text: 'Wait a moment and try again.',
      retryAt: seconds === null ? undefined : Date.now() + seconds * 1000,
    });
  } else if (error.status === 507) {
    void quotaReached();
  } else if (error.kind === 'network') {
    notices.show({
      key: 'network',
      variant: 'danger',
      title: 'Cannot reach the server.',
      text: 'Check your connection and try again.',
      dismissible: true,
    });
  } else {
    notices.show({
      key: 'server',
      variant: 'danger',
      title: 'Something went wrong on the server.',
      text: 'If it keeps happening, send this reference to your administrator:',
      requestId: error.requestId ?? undefined,
      dismissible: true,
    });
  }
}
