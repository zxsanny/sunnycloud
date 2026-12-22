import Activity from '@lucide/svelte/icons/activity';
import Database from '@lucide/svelte/icons/database';
import Folder from '@lucide/svelte/icons/folder';
import FolderInput from '@lucide/svelte/icons/folder-input';
import HardDrive from '@lucide/svelte/icons/hard-drive';
import House from '@lucide/svelte/icons/house';
import Laptop from '@lucide/svelte/icons/laptop';
import Lock from '@lucide/svelte/icons/lock';
import Mail from '@lucide/svelte/icons/mail';
import Trash2 from '@lucide/svelte/icons/trash-2';
import User from '@lucide/svelte/icons/user';
import Users from '@lucide/svelte/icons/users';
import UsersRound from '@lucide/svelte/icons/users-round';
import type { Component } from 'svelte';
import { tabOf, type Tab } from '../admin/view';

export interface NavItem {
  label: string;
  href: string;
  icon: Component<{ class?: string; 'aria-hidden'?: boolean | 'true' | 'false' }>;
  /** Whether the page at this path and query is this item's page. */
  current: (path: string, query: URLSearchParams) => boolean;
}

/**
 * The sections of the mockups that have a page. "Shared links" and "Devices" (an anchor on the account page)
 * are drawn in the mockups but have no route or scroll target yet, so they are not listed (task AZ-3956 report).
 */
export const SECTIONS: NavItem[] = [
  {
    label: 'Files',
    href: '/',
    icon: Folder,
    current: (path) => path === '/' || path.startsWith('/folders/'),
  },
  {
    label: 'Shared with me',
    href: '/shared',
    icon: UsersRound,
    current: (path) => path === '/shared' || path.startsWith('/shared/'),
  },
  // Only in a build that has the vault page (vite.config.ts).
  ...(__VAULT_PAGE__
    ? [
        {
          label: 'Vaults',
          href: '/vaults',
          icon: Lock,
          current: (path: string) => path === '/vaults' || path.startsWith('/vaults/'),
        },
      ]
    : []),
  { label: 'Trash', href: '/trash', icon: Trash2, current: (path) => path === '/trash' },
  {
    label: 'Import',
    href: '/imports/google-drive',
    icon: FolderInput,
    current: (path) => path.startsWith('/imports/'),
  },
  { label: 'Account', href: '/account', icon: User, current: (path) => path === '/account' },
];

const adminItem = (tab: Tab, label: string, icon: NavItem['icon']): NavItem => ({
  label,
  href: `/admin?tab=${tab}`,
  icon,
  current: (path, query) => path === '/admin' && tabOf(query.get('tab')) === tab,
});

/** Shown to the admin role only; the server answers 403 to anyone else. */
export const ADMIN: NavItem[] = [
  adminItem('users', 'Users', Users),
  adminItem('teams', 'Teams', House),
  adminItem('invites', 'Invites', Mail),
  adminItem('quotas', 'Quotas', Database),
  adminItem('health', 'Health', Activity),
  adminItem('data-servers', 'Data servers', HardDrive),
  adminItem('lent-computers', 'Lent computers', Laptop),
];

/** Up to two initials of a display name for the avatar; an empty name has none. */
export function initials(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  const letters = words.length > 1 ? [words[0], words[words.length - 1]] : words.slice(0, 1);
  return letters
    .map((word) => [...(word ?? '')][0] ?? '')
    .join('')
    .toUpperCase();
}
