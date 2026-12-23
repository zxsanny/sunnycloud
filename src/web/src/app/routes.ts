import type { PageComponent, RouteDef } from '$lib/router';
import { matchRoute } from '$lib/router';
import AccountPage from '../pages/AccountPage.svelte';
import AdminPage from '../pages/AdminPage.svelte';
import AppReturnPage from '../pages/AppReturnPage.svelte';
import AppSignInPage from '../pages/AppSignInPage.svelte';
import DeviceApprovalPage from '../pages/DeviceApprovalPage.svelte';
import FilesPage from '../pages/FilesPage.svelte';
import GoogleDriveImportPage from '../pages/GoogleDriveImportPage.svelte';
import LicencesPage from '../pages/LicencesPage.svelte';
import NotFoundPage from '../pages/NotFoundPage.svelte';
import PrivacyPage from '../pages/PrivacyPage.svelte';
import SetupPage from '../pages/SetupPage.svelte';
import SharePublicPage from '../pages/SharePublicPage.svelte';
import SharedWithMePage from '../pages/SharedWithMePage.svelte';
import SignInPage from '../pages/SignInPage.svelte';
import TermsPage from '../pages/TermsPage.svelte';
import TrashPage from '../pages/TrashPage.svelte';
import VaultPage from '$vault-page';

/** `/invite#<token>` is the sign-in page in its invite state. */
export const routes: RouteDef<PageComponent>[] = [
  { path: '/', component: FilesPage },
  { path: '/folders/:id', component: FilesPage },
  // What others share with the person: the list, and a folder of one share.
  { path: '/shared', component: SharedWithMePage },
  // A vault somebody shares with the person (ADR-021); before the folder route, which would take `vault` for an id.
  { path: '/shared/:share/vault', component: VaultPage },
  { path: '/shared/:share/vault/:id', component: VaultPage },
  { path: '/shared/:share/:id', component: FilesPage },
  // What the person deleted and can still restore (ADR-008).
  { path: '/trash', component: TrashPage },
  { path: '/account', component: AccountPage },
  // Google Drive import (AZ-4726); Google's callback sends the browser here (11's `DRIVE_ROUTE`).
  { path: '/imports/google-drive', component: GoogleDriveImportPage },
  { path: '/admin', component: AdminPage },
  { path: '/device', component: DeviceApprovalPage },
  // The v1.0 placeholder, or the v1.2 vault page in a build with WEB_VAULT_PAGE=1 (vite.config.ts, E-26/c18).
  { path: '/vaults', component: VaultPage },
  { path: '/vaults/new', component: VaultPage },
  { path: '/vaults/:vault', component: VaultPage },
  { path: '/vaults/:vault/:id', component: VaultPage },
  // The addresses while an account had one vault: they lead to the list.
  { path: '/vault', component: VaultPage },
  { path: '/vault/:id', component: VaultPage },
  { path: '/login', component: SignInPage, public: true },
  { path: '/invite', component: SignInPage, public: true },
  { path: '/setup', component: SetupPage, public: true },
  // The third-party notices (owner decision D36): open to everyone, signed in or not.
  { path: '/licences', component: LicencesPage, public: true },
  // Google's consent screen links to both addresses: they stay as they are.
  { path: '/privacy', component: PrivacyPage, public: true },
  { path: '/terms', component: TermsPage, public: true },
  // A phone app's sign-in. Installed apps open the first address: it and its parameters never change.
  { path: '/app-sign-in', component: AppSignInPage, public: true },
  { path: '/app-return', component: AppReturnPage, public: true },
  // The public share page: no session, no app shell. `/s` is the address after the token was removed from it.
  { path: '/s/:token', component: SharePublicPage, public: true },
  { path: '/s', component: SharePublicPage, public: true },
];

export const notFound: PageComponent = NotFoundPage;

export function isPublicPath(path: string): boolean {
  return matchRoute(routes, path)?.route.public === true;
}
