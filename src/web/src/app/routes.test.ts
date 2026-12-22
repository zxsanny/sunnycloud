import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { matchRoute } from '$lib/router';
import VaultPage from '../pages/VaultPage.svelte';
import { isPublicPath, routes } from './routes';

describe('the client routes of the web app', () => {
  it.each([
    '/',
    '/folders/0190a1b2-0000-7000-8000-000000000001',
    '/account',
    '/admin',
    '/device',
    '/login',
    '/invite',
    '/setup',
    '/app-sign-in',
    '/app-return',
    '/s/share-token',
    '/vaults',
    '/vaults/new',
    '/vaults/0190a1b2-0000-7000-8000-000000000001',
    '/vaults/0190a1b2-0000-7000-8000-000000000001/0190a1b2-0000-7000-8000-000000000002',
    '/vault',
    '/imports/google-drive',
  ])('has a page for %s', (path) => {
    // Act
    const found = matchRoute(routes, path);

    // Assert
    expect(found).not.toBeNull();
  });

  it('has no page for an unknown path, which then shows the not-found page', () => {
    // Act
    const found = matchRoute(routes, '/files/x/y');

    // Assert
    expect(found).toBeNull();
  });

  it('opens the sign-in, invite, setup, licences, privacy, terms and share pages without a session and nothing else', () => {
    // Act
    const open = routes.filter((route) => isPublicPath(route.path)).map((route) => route.path);

    // Assert
    expect(open).toEqual([
      '/login',
      '/invite',
      '/setup',
      '/licences',
      '/privacy',
      '/terms',
      '/app-sign-in',
      '/app-return',
      '/s/:token',
      '/s',
    ]);
  });

  it('shows the v1.0 vault placeholder on /vaults', () => {
    // Act
    const page = matchRoute(routes, '/vaults')?.route.component;
    render(VaultPage);

    // Assert
    expect(page).toBe(VaultPage);
    expect(screen.getByText(/not available in this version/)).toBeInTheDocument();
  });
});
