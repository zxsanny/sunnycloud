import { cleanup, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json, problem, stubServer } from '../../tests/support/http';
import { followExternal, navigate, route } from '$lib/router';
import AppReturnPage from './AppReturnPage.svelte';
import AppSignInPage from './AppSignInPage.svelte';
import SignInPage from './SignInPage.svelte';

vi.mock('$lib/router', async (importOriginal) => ({
  ...(await importOriginal<typeof import('$lib/router')>()),
  followExternal: vi.fn(),
}));

const AUTH_URL = 'https://accounts.google.com/o/oauth2/v2/auth?state=s';
const CHALLENGE = 'c'.repeat(43);
const STATE = 's'.repeat(43);
const OPENED = `/app-sign-in?client=android&code_challenge=${CHALLENGE}&state=${STATE}`;

function serve(setupRequired = false) {
  return stubServer({
    'GET /api/v1/auth/providers': json({
      providers: [{ key: 'oidc', display_name: 'Google' }],
      setup_required: setupRequired,
    }),
    'GET /api/v1/accounts/me': problem(401, 'unauthenticated'),
    'POST /api/v1/auth/login-attempts': json({ authorization_url: AUTH_URL }, 201),
  });
}

beforeEach(() => {
  sessionStorage.clear();
  vi.mocked(followExternal).mockClear();
});
afterEach(() => vi.unstubAllGlobals());

describe("a phone app's sign-in in the browser", () => {
  it('starts only with a tap, and then with the challenge of the app', async () => {
    // Arrange
    const user = userEvent.setup();
    navigate(OPENED, { replace: true });
    const { calls } = serve();
    render(AppSignInPage);
    const button = await screen.findByRole('button', { name: /Continue with Google/ });
    const before = calls.filter((c) => c.url.pathname === '/api/v1/auth/login-attempts').length;

    // Act
    await user.click(button);

    // Assert
    expect(before).toBe(0);
    expect(calls.find((c) => c.url.pathname === '/api/v1/auth/login-attempts')?.body).toEqual({
      provider: 'oidc',
      return_to: '/app-return',
      client_kind: 'android',
      code_challenge: CHALLENGE,
    });
    expect(followExternal).toHaveBeenCalledExactlyOnceWith(AUTH_URL);
  });

  it('opens the app with the code and the state, and the code leaves the address bar', async () => {
    // Arrange
    const user = userEvent.setup();
    navigate(OPENED, { replace: true });
    serve();
    render(AppSignInPage).unmount();
    navigate('/app-return?code=C1', { replace: true });

    // Act
    render(AppReturnPage);
    await user.click(screen.getByRole('button', { name: 'Return to the app' }));

    // Assert
    const address = `com.zxsanny.drive://auth?code=C1&state=${STATE}`;
    expect(vi.mocked(followExternal).mock.calls).toEqual([[address], [address]]);
    expect(route.relative).toBe('/app-return');
    expect(sessionStorage).toHaveLength(0);
  });

  it('opens no app for a code this browser did not ask for', () => {
    // Arrange
    navigate('/app-return?code=C1', { replace: true });

    // Act
    render(AppReturnPage);

    // Assert
    expect(screen.getByText('This sign-in has ended.')).toBeInTheDocument();
    expect(followExternal).not.toHaveBeenCalled();
  });

  it('shows a failed sign-in with the same attempt to try again and a way back to the app', async () => {
    // Arrange
    const user = userEvent.setup();
    navigate(OPENED, { replace: true });
    const { calls } = serve();
    render(AppSignInPage).unmount();
    navigate('/login?error=invitation_required', { replace: true });
    render(SignInPage).unmount();
    const movedTo = route.path;

    // Act
    render(AppSignInPage);
    await user.click(await screen.findByRole('button', { name: /Continue with Google/ }));
    await user.click(screen.getByRole('button', { name: 'Back to the app' }));

    // Assert
    expect(movedTo).toBe('/app-sign-in');
    expect(screen.getByText('This account is not invited.')).toBeInTheDocument();
    expect(calls.find((c) => c.url.pathname === '/api/v1/auth/login-attempts')?.body).toMatchObject(
      { code_challenge: CHALLENGE },
    );
    expect(followExternal).toHaveBeenLastCalledWith(
      `com.zxsanny.drive://auth?error=access_denied&state=${STATE}`,
    );
  });

  it.each([
    '/app-sign-in',
    `/app-sign-in?client=web&code_challenge=${CHALLENGE}&state=${STATE}`,
    `/app-sign-in?client=android&code_challenge=short&state=${STATE}`,
    `/app-sign-in?client=android&code_challenge=${CHALLENGE}`,
  ])('offers no sign-in for the incomplete address %s', (address) => {
    // Arrange
    navigate(address, { replace: true });
    const { calls } = serve();

    // Act
    render(AppSignInPage);

    // Assert
    expect(screen.getByText('This sign-in is not complete.')).toBeInTheDocument();
    expect(calls).toHaveLength(0);
  });

  it('says what to do while the server has no accounts', async () => {
    // Arrange
    navigate(OPENED, { replace: true });
    serve(true);

    // Act
    render(AppSignInPage);

    // Assert
    expect(await screen.findByText('This server is not set up yet.')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Continue with/ })).toBeNull();
  });

  it('forgets the attempt of an app when the user signs in to the web app in the same tab', async () => {
    // Arrange
    navigate(OPENED, { replace: true });
    serve();
    render(AppSignInPage).unmount();
    navigate('/login', { replace: true });

    // Act
    render(SignInPage);

    // Assert
    await waitFor(() => expect(sessionStorage).toHaveLength(0));
  });
});

describe('the sign-in buttons of the iPhone app (IT-18-1)', () => {
  const apple = { key: 'apple', kind: 'apple', display_name: 'Apple' };
  const github = { key: 'github', kind: 'github', display_name: 'GitHub' };
  const google = { key: 'google', kind: 'oidc', display_name: 'Google' };

  async function shown(client: 'ios' | 'android', providers: (typeof apple)[]) {
    navigate(`/app-sign-in?client=${client}&code_challenge=${CHALLENGE}&state=${STATE}`, {
      replace: true,
    });
    stubServer({ 'GET /api/v1/auth/providers': json({ providers, setup_required: false }) });
    render(AppSignInPage);
    await waitFor(() => expect(screen.queryByLabelText('Loading sign-in options')).toBeNull());
    return {
      buttons: screen
        .queryAllByRole('button', { name: /Continue with/ })
        .map((button) => button.textContent.replace(/^.*Continue with /s, '').trim()),
      refused: screen.queryByText('You cannot sign in on an iPhone with this server.') !== null,
    };
  }

  it('offers every provider beside Sign in with Apple, and Apple alone', async () => {
    expect(await shown('ios', [apple, github, google])).toEqual({
      buttons: ['Apple', 'GitHub', 'Google'],
      refused: false,
    });
    cleanup();
    expect(await shown('ios', [apple])).toEqual({ buttons: ['Apple'], refused: false });
  });

  it('offers neither GitHub nor Google without Sign in with Apple', async () => {
    expect(await shown('ios', [github])).toEqual({ buttons: [], refused: true });
    cleanup();
    expect(await shown('ios', [google])).toEqual({ buttons: [], refused: true });
  });

  it('leaves the buttons of the Android app as they are', async () => {
    expect(await shown('android', [github])).toEqual({ buttons: ['GitHub'], refused: false });
  });
});

describe('a browser that blocks storage', () => {
  afterEach(() => vi.restoreAllMocks());

  function blockStorage() {
    const refuse = () => {
      throw new DOMException('The operation is insecure.', 'SecurityError');
    };
    vi.stubGlobal('sessionStorage', {
      getItem: refuse,
      setItem: refuse,
      removeItem: refuse,
      clear: refuse,
      key: refuse,
      length: 0,
    });
    vi.spyOn(console, 'warn').mockImplementation(() => undefined);
  }

  it.each(['/login', '/login?error=access_denied'])(
    'shows the sign-in options of the web app at %s',
    async (path) => {
      // Arrange
      blockStorage();
      serve();
      navigate(path, { replace: true });

      // Act
      render(SignInPage);

      // Assert
      expect(
        await screen.findByRole('button', { name: /Continue with Google/ }),
      ).toBeInTheDocument();
      expect(route.relative).toBe(path);
    },
  );

  it('tells the phone sign-in that it cannot be remembered, and starts none', async () => {
    // Arrange
    blockStorage();
    const server = serve();
    navigate(OPENED, { replace: true });

    // Act
    render(AppSignInPage);

    // Assert
    expect(
      await screen.findByText('This browser does not let the page remember the sign-in.'),
    ).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Continue with/ })).not.toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Back to the app' })).toBeInTheDocument();
    expect(server.calls.filter((call) => call.url.pathname.startsWith('/api/v1/auth/'))).toEqual(
      [],
    );
  });

  it('ends the return page without opening the app', () => {
    // Arrange
    blockStorage();
    navigate('/app-return?code=C1', { replace: true });

    // Act
    render(AppReturnPage);

    // Assert
    expect(screen.getByText('This sign-in has ended.')).toBeInTheDocument();
    expect(followExternal).not.toHaveBeenCalled();
  });
});
