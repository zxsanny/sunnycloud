import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json, stubServer } from '../../tests/support/http';
import type { ApiError } from '$lib/api';
import { NoticeArea, notices } from '$lib/notices';
import { navigate } from '$lib/router';
import { handleApiError } from './handleApiError';

function failure(status: number, code: string, extra: Partial<ApiError> = {}): ApiError {
  return {
    kind: 'http',
    status,
    code,
    title: null,
    reason: null,
    requestId: null,
    retryAfterSeconds: null,
    minVersion: null,
    updateUrl: null,
    needBlocks: null,
    ...extra,
  };
}

/** The banner tokens of each variant (Banner.svelte, DESIGN.md section 5). */
const LOOK = {
  warning: ['bg-warning-bg', 'text-warning-on'],
  danger: ['bg-danger-bg', 'text-danger-on'],
};

beforeEach(() => {
  notices.items = [];
  navigate('/', { replace: true });
});
afterEach(() => {
  vi.unstubAllGlobals();
});

describe('the app-level notices render as banners (AC-8)', () => {
  it('shows the upgrade notice as a warning banner with a Reload action', async () => {
    // Arrange
    const reload = vi.fn();
    vi.stubGlobal('location', { ...location, reload });
    const user = userEvent.setup();
    render(NoticeArea);

    // Act
    handleApiError(failure(426, 'upgrade_required'));
    const banner = await screen.findByRole('alert');
    await user.click(screen.getByRole('button', { name: 'Reload' }));

    // Assert
    expect(banner).toHaveClass(...LOOK.warning);
    expect(banner).toHaveTextContent('A newer version of sunnycloud is required.');
    expect(reload).toHaveBeenCalledOnce();
  });

  it('shows the rate limit as a warning banner with its countdown', async () => {
    // Arrange
    render(NoticeArea);

    // Act
    handleApiError(failure(429, 'rate_limited', { retryAfterSeconds: 42 }));

    // Assert
    const banner = await screen.findByRole('alert');
    expect(banner).toHaveClass(...LOOK.warning);
    expect(banner).toHaveTextContent(/Try again in 4[12] seconds\./);
  });

  it('shows the quota notice as a danger banner with the numbers of the quota view', async () => {
    // Arrange
    stubServer({
      'GET /api/v1/accounts/me/quota': json({
        limit_bytes: null,
        effective_limit: 100_000_000_000,
        used: 100_000_000_000,
        reserved: 0,
        shared_free: null,
      }),
    });
    render(NoticeArea);

    // Act
    handleApiError(failure(507, 'quota_exceeded'));

    // Assert
    const banner = await screen.findByRole('alert');
    expect(banner).toHaveClass(...LOOK.danger);
    expect(banner).toHaveTextContent('Storage quota reached.');
    expect(banner).toHaveTextContent('100.0 GB of 100.0 GB');
  });

  it('shows a server error as a danger banner with the request id in mono and a working copy', async () => {
    // Arrange
    const user = userEvent.setup();
    render(NoticeArea);

    // Act
    handleApiError(failure(500, 'internal', { requestId: '01JC8Z4V7K2M9QXT' }));
    const banner = await screen.findByRole('alert');
    await user.click(screen.getByRole('button', { name: 'Copy reference' }));

    // Assert
    expect(banner).toHaveClass(...LOOK.danger);
    expect(screen.getByText('01JC8Z4V7K2M9QXT')).toHaveClass('font-code');
    expect(await navigator.clipboard.readText()).toBe('01JC8Z4V7K2M9QXT');
    expect(screen.getByRole('button', { name: 'Copy reference' })).toHaveTextContent('Copied');
  });
});
