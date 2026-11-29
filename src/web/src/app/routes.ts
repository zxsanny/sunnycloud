import type { PageComponent, RouteDef } from '$lib/router';
import { matchRoute } from '$lib/router';
import AccountPage from '../pages/AccountPage.svelte';
import AdminPage from '../pages/AdminPage.svelte';
import DeviceApprovalPage from '../pages/DeviceApprovalPage.svelte';
import FilesPage from '../pages/FilesPage.svelte';
import NotFoundPage from '../pages/NotFoundPage.svelte';
import SetupPage from '../pages/SetupPage.svelte';
import SharePublicPage from '../pages/SharePublicPage.svelte';
import SignInPage from '../pages/SignInPage.svelte';
import VaultPage from '../pages/VaultPage.svelte';

/** `/invite#<token>` is the sign-in page in its invite state. */
export const routes: RouteDef<PageComponent>[] = [
  { path: '/', component: FilesPage },
  { path: '/folders/:id', component: FilesPage },
  { path: '/account', component: AccountPage },
  { path: '/admin', component: AdminPage },
  { path: '/device', component: DeviceApprovalPage },
  // v1.0 placeholder; the v1.2 vault page replaces it behind a build flag (E-26/c18).
  { path: '/vault', component: VaultPage },
  { path: '/login', component: SignInPage, public: true },
  { path: '/invite', component: SignInPage, public: true },
  { path: '/setup', component: SetupPage, public: true },
  // The public share page: no session, no app shell. `/s` is the address after the token was removed from it.
  { path: '/s/:token', component: SharePublicPage, public: true },
  { path: '/s', component: SharePublicPage, public: true },
];

export const notFound: PageComponent = NotFoundPage;

export function isPublicPath(path: string): boolean {
  return matchRoute(routes, path)?.route.public === true;
}
