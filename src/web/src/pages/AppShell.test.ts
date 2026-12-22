import { render, screen, waitFor, within } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { account, json, stubServer } from '../../tests/support/http';
import { navigate, startRouter } from '$lib/router';
import { session } from '$lib/session';
import { modalDialog } from '$lib/ui';
import ShellHarness from './shell/fixtures/ShellHarness.svelte';
import { initials } from './shell/nav';

const QUOTA = {
  limit_bytes: null,
  effective_limit: 100e9,
  used: 38.2e9,
  reserved: 0,
  shared_free: null,
};

function serve(role: 'user' | 'admin', quota: unknown = QUOTA) {
  return stubServer({
    'GET /api/v1/accounts/me': json({ ...account, role }),
    'GET /api/v1/accounts/me/quota': json(quota),
    'DELETE /api/v1/sessions/current': new Response(null, { status: 204 }),
  });
}

let stopRouter: () => void;
beforeEach(() => {
  session.status = 'idle';
  session.account = null;
  navigate('/', { replace: true });
  stopRouter = startRouter();
});
afterEach(() => {
  stopRouter();
  vi.unstubAllGlobals();
});

const sidebar = () => screen.getByRole('complementary', { name: 'Main' });

describe('the app shell: role (AC-7)', () => {
  it('shows the admin group with its seven sections to an admin', async () => {
    // Arrange
    serve('admin');

    // Act
    render(ShellHarness);

    // Assert
    const nav = await within(sidebar()).findByRole('navigation', { name: 'Admin' });
    expect(
      within(nav)
        .getAllByRole('link')
        .map((link) => link.getAttribute('href')),
    ).toEqual([
      '/admin?tab=users',
      '/admin?tab=teams',
      '/admin?tab=invites',
      '/admin?tab=quotas',
      '/admin?tab=health',
      '/admin?tab=data-servers',
      '/admin?tab=lent-computers',
    ]);
  });

  it('shows no admin group to a plain user', async () => {
    // Arrange
    serve('user');

    // Act
    render(ShellHarness);

    // Assert
    await waitFor(() => expect(session.status).toBe('ready'));
    expect(screen.queryByRole('navigation', { name: 'Admin' })).toBeNull();
    expect(within(sidebar()).getByRole('navigation', { name: 'Sections' })).toBeInTheDocument();
  });
});

describe('the app shell: storage meter (AC-7)', () => {
  it('shows exactly the numbers of the quota view', async () => {
    // Arrange
    const { calls } = serve('user');

    // Act
    render(ShellHarness);

    // Assert
    const meter = await within(sidebar()).findByRole('progressbar', { name: 'Storage used' });
    expect(meter).toHaveAttribute('aria-valuenow', '38');
    expect(sidebar()).toHaveTextContent('38.2 GB of 100.0 GB');
    expect(calls.filter((call) => call.url.pathname === '/api/v1/accounts/me/quota')).toHaveLength(
      1,
    );
  });

  it('shows the space everyone shares instead of a limit', async () => {
    // Arrange
    serve('user', { ...QUOTA, effective_limit: 1.3e12, used: 63.3e6, shared_free: 1.3e12 });

    // Act
    render(ShellHarness);

    // Assert
    expect(await within(sidebar()).findByText('1.3 TB free for everyone')).toBeInTheDocument();
    expect(sidebar()).toHaveTextContent('63.3 MB used by you');
    expect(within(sidebar()).queryByRole('progressbar', { name: 'Storage used' })).toBeNull();
  });

  it('says so when the quota view cannot be read', async () => {
    // Arrange
    stubServer({
      'GET /api/v1/accounts/me': json(account),
      'GET /api/v1/accounts/me/quota': json({ code: 'forbidden' }, 403),
    });

    // Act
    render(ShellHarness);

    // Assert
    expect(
      await within(sidebar()).findByText('Storage use is not available right now.'),
    ).toBeInTheDocument();
  });
});

describe('the app shell: navigation (AC-7)', () => {
  it('marks the current section with aria-current and the sun indicator', async () => {
    // Arrange
    serve('admin');
    navigate('/admin?tab=quotas', { replace: true });

    // Act
    render(ShellHarness);

    // Assert
    const quotas = await within(sidebar()).findByRole('link', { name: 'Quotas' });
    expect(quotas).toHaveAttribute('aria-current', 'page');
    expect(quotas).toHaveClass('bg-action-subtle', 'before:bg-sun', 'before:w-[3px]');
    expect(within(sidebar()).getByRole('link', { name: 'Users' })).not.toHaveAttribute(
      'aria-current',
    );
  });

  it('is a 248 px sidebar on lg and a 72 px icon rail on md, and the main panel stops at 1440 px', async () => {
    // Arrange
    serve('user');

    // Act
    const { container } = render(ShellHarness);

    // Assert
    const grid = container.firstElementChild;
    expect(grid).toHaveClass(
      'md:grid-cols-[72px_minmax(0,1fr)]',
      'lg:grid-cols-[248px_minmax(0,1fr)]',
    );
    expect(sidebar()).toHaveClass('hidden', 'md:flex');
    const label = within(sidebar()).getByText('Files');
    expect(label).toHaveClass('max-lg:sr-only');
    expect(screen.getByRole('heading', { name: 'Page content' }).parentElement).toHaveClass(
      'max-w-[1440px]',
    );
  });

  it('opens the drawer on sm with 44 px targets, closes it on Escape and gives the focus back', async () => {
    // Arrange
    serve('admin');
    const user = userEvent.setup();
    render(ShellHarness);
    const menu = screen.getByRole('button', { name: 'Open navigation' });
    expect(menu).toHaveClass('size-11', 'md:hidden');

    // Act
    await user.click(menu);

    // Assert
    const drawer = screen.getByRole('dialog', { name: 'Navigation' });
    expect(screen.getByRole('button', { name: 'Close navigation' })).toHaveFocus();
    for (const link of within(drawer).getAllByRole('link')) expect(link).toHaveClass('h-11');
    expect(await within(drawer).findByRole('navigation', { name: 'Admin' })).toBeInTheDocument();
    expect(within(drawer).getByText('Files')).not.toHaveClass('max-lg:sr-only');

    // Act
    await user.keyboard('{Escape}');

    // Assert
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(menu).toHaveFocus();
  });

  it('closes the drawer when the window grows to md, and a dialog then opens normally', async () => {
    // Arrange
    serve('user');
    const listeners: ((event: { matches: boolean }) => void)[] = [];
    vi.stubGlobal('matchMedia', (query: string) => ({
      media: query,
      matches: false,
      addEventListener: (_type: string, listener: (event: { matches: boolean }) => void) =>
        listeners.push(listener),
      removeEventListener: () => {},
    }));
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const user = userEvent.setup();
    render(ShellHarness);
    await user.click(screen.getByRole('button', { name: 'Open navigation' }));
    expect(screen.getByRole('dialog', { name: 'Navigation' })).toBeInTheDocument();

    // Act
    for (const listener of listeners) listener({ matches: true });
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    const later = document.createElement('div');
    document.body.append(later);
    const close = modalDialog(() => {})(later);

    // Assert
    expect(error).not.toHaveBeenCalled();
    if (typeof close === 'function') close();
    later.remove();
    error.mockRestore();
  });

  it('closes the drawer when a section is chosen', async () => {
    // Arrange
    serve('user');
    const user = userEvent.setup();
    render(ShellHarness);
    await user.click(screen.getByRole('button', { name: 'Open navigation' }));

    // Act
    await user.click(
      within(screen.getByRole('dialog', { name: 'Navigation' })).getByRole('link', {
        name: 'Account',
      }),
    );

    // Assert
    expect(location.pathname).toBe('/account');
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('puts the panel slot in a bottom sheet on sm and bottom right from md', () => {
    // Arrange
    serve('user');

    // Act
    render(ShellHarness, { withPanel: true });

    // Assert
    const slot = screen.getByRole('complementary', { name: 'Transfers' }).parentElement;
    expect(slot).toHaveClass('fixed', 'inset-x-0', 'bottom-0', 'md:right-6', 'md:w-[420px]');
  });
});

describe('the app shell: account menu', () => {
  it('opens from the avatar with the account, the theme choice and sign out', async () => {
    // Arrange
    serve('user');
    const user = userEvent.setup();
    render(ShellHarness);
    const toggle = await screen.findByRole('button', { name: 'Account menu for Marta Hryn' });

    // Act
    await user.click(toggle);

    // Assert
    expect(toggle).toHaveAttribute('aria-expanded', 'true');
    expect(screen.getByText('marta@example.org')).toBeInTheDocument();
    expect(screen.getByRole('group', { name: 'Theme' })).toBeInTheDocument();
    const popup = document.getElementById(
      toggle.getAttribute('aria-controls') ?? '',
    ) as HTMLElement;
    expect(within(popup).getByRole('link', { name: 'Account' })).toHaveAttribute(
      'href',
      '/account',
    );

    // Act
    await user.keyboard('{Escape}');

    // Assert
    expect(toggle).toHaveAttribute('aria-expanded', 'false');
    expect(toggle).toHaveFocus();
  });

  it('signs out and goes to the sign-in page', async () => {
    // Arrange
    serve('user');
    const user = userEvent.setup();
    render(ShellHarness);
    await user.click(await screen.findByRole('button', { name: 'Account menu for Marta Hryn' }));

    // Act
    await user.click(screen.getByRole('button', { name: 'Sign out' }));

    // Assert
    await waitFor(() => expect(location.pathname).toBe('/login'));
    expect(session.status).toBe('signed-out');
  });
});

describe('avatar initials', () => {
  it.each([
    ['Marta Hryn', 'MH'],
    ['oleh', 'O'],
    ['  Ann  Marie  Lee ', 'AL'],
    ['', ''],
  ])('of %j are %j', (name, expected) => {
    // Act
    const result = initials(name);

    // Assert
    expect(result).toBe(expected);
  });
});
