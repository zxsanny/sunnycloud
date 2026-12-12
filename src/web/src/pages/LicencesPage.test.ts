import { cleanup, render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, onTestFinished, vi } from 'vitest';
import { json, problem, stubServer } from '../../tests/support/http';
import { App } from '../app';
import { navigate, startRouter } from '$lib/router';
import { session } from '$lib/session';
import LicencesPage from './LicencesPage.svelte';

const NOTICES = 'GET /third-party-licences.txt';

const text = (body: string, status = 200) =>
  new Response(body, { status, headers: { 'Content-Type': 'text/plain; charset=utf-8' } });

beforeEach(() => {
  session.status = 'idle';
  session.account = null;
  navigate('/licences', { replace: true });
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  history.replaceState(null, '', '/');
});

describe('the licences page', () => {
  it('shows the notices file as literal text and builds no element from it (AC-2)', async () => {
    // Arrange
    const hostile = 'evil 1.0.0 (MIT)\n<script>alert(1)</script><img src=x onerror=alert(2)>';
    stubServer({ [NOTICES]: text(hostile) });

    // Act
    const { container } = render(LicencesPage);

    // Assert
    const block = await screen.findByText(/evil 1\.0\.0/);
    expect(block.tagName).toBe('PRE');
    expect(block.textContent).toBe(hostile);
    expect(container.querySelector('script, img')).toBeNull();
  });

  it('says the list could not be loaded when the file is missing, and loads it on retry (AC-4)', async () => {
    // Arrange
    let reply = text('Not found', 404);
    stubServer({ [NOTICES]: () => reply });
    render(LicencesPage);
    expect(
      await screen.findByRole('heading', { name: 'The licence list could not be loaded' }),
    ).toBeVisible();
    reply = text('svelte 5.0.0 (MIT)');

    // Act
    await userEvent.click(screen.getByRole('button', { name: 'Try again' }));

    // Assert
    expect(await screen.findByText('svelte 5.0.0 (MIT)')).toBeVisible();
  });

  it('opens from the sign-in page for a signed-out visitor without a sign-in redirect (AC-3)', async () => {
    // Arrange
    stubServer({
      'GET /api/v1/auth/providers': json({
        providers: [{ key: 'oidc', display_name: 'Google' }],
        setup_required: false,
      }),
      'GET /api/v1/accounts/me': problem(401, 'unauthenticated'),
      [NOTICES]: text('svelte 5.0.0 (MIT)'),
    });
    navigate('/login', { replace: true });
    const stopRouter = startRouter();
    onTestFinished(stopRouter);
    render(App);

    // Act
    await userEvent.click(await screen.findByRole('link', { name: 'Open-source licences' }));

    // Assert
    expect(await screen.findByRole('heading', { name: 'Open-source licences' })).toBeVisible();
    expect(await screen.findByText('svelte 5.0.0 (MIT)')).toBeVisible();
    expect(globalThis.location.pathname).toBe('/licences');
  });
});
