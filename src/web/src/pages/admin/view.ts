import type { Account, AdminHealth } from '$lib/api';
import { formatDate } from '$lib/format';
import type { AdminUser } from './UserList.svelte';

export const TABS = [
  'users',
  'teams',
  'invites',
  'quotas',
  'activity',
  'health',
  'data-servers',
  'lent-computers',
] as const;
export type Tab = (typeof TABS)[number];

export const TAB_LABELS: Record<Tab, string> = {
  users: 'Users',
  teams: 'Teams',
  invites: 'Invites',
  quotas: 'Quotas',
  activity: 'Activity',
  health: 'Health',
  'data-servers': 'Data servers',
  'lent-computers': 'Lent computers',
};

/** The tab a `?tab=` value names; a missing or unknown value opens Users. */
export function tabOf(value: string | null): Tab {
  return TABS.find((tab) => tab === value) ?? 'users';
}

/** Navigation and admin routes are shown to the admin role only; the server still answers 403 to anyone else. */
export function isAdmin(account: Account | null | undefined): boolean {
  return account?.role === 'admin';
}

export type QuotaUnit = 'GB' | 'TB';

const UNIT_DIGITS: Record<QuotaUnit, number> = { GB: 9, TB: 12 };

export type LimitParse = { ok: true; bytes: number } | { ok: false; reason: string };

/**
 * A typed quota in decimal units (1 GB = 10^9 bytes, as everywhere in the app) as whole bytes.
 * The digits are split instead of multiplied so `0.1` GB is exactly 100000000.
 */
export function limitBytes(text: string, unit: QuotaUnit): LimitParse {
  const typed = text.trim();
  const match = /^(\d+)(?:\.(\d+))?$/.exec(typed);
  if (match === null) return { ok: false, reason: 'Enter a number, such as 250 or 1.5.' };
  const digits = UNIT_DIGITS[unit];
  const fraction = match[2] ?? '';
  if (fraction.length > digits) {
    return {
      ok: false,
      reason: `A limit must be a whole number of bytes: use at most ${digits} decimals in ${unit}.`,
    };
  }
  const bytes = BigInt(match[1] + fraction.padEnd(digits, '0'));
  if (bytes > BigInt(Number.MAX_SAFE_INTEGER)) {
    return { ok: false, reason: 'This limit is too large.' };
  }
  return { ok: true, bytes: Number(bytes) };
}

/** The positions of a limit slider: `step` bytes apart, and the last one, the end of the disk, is no limit. */
export interface LimitScale {
  step: number;
  positions: number;
}

/** A round step (1, 2 or 5 of a decimal unit) that gives a disk at most 200 positions. */
export function limitScale(disk: number): LimitScale {
  let step = 1;
  for (let power = 1; disk / step > 200; power *= 10) {
    step = [1, 2, 5, 10].map((digit) => digit * power).find((size) => disk / size <= 200) ?? step;
  }
  return { step, positions: Math.max(1, Math.ceil(disk / step)) };
}

/** The limit at a position; null at the last one. */
export function limitAt(scale: LimitScale, position: number): number | null {
  return position >= scale.positions ? null : position * scale.step;
}

/** The position nearest to a stored limit, which may lie between two of them or past the disk. */
export function positionOf(scale: LimitScale, limit: number | null): number {
  if (limit === null) return scale.positions;
  return Math.min(scale.positions, Math.max(1, Math.round(limit / scale.step)));
}

export type HealthState = 'ok' | 'degraded' | 'down';

export interface Readiness {
  state: HealthState;
  /** The checks that are not ok, worst first, in the server's order within one status. */
  failing: string[];
}

const SEVERITY: Record<HealthState, number> = { ok: 0, degraded: 1, down: 2 };

/** The worst status of the checks wins; an empty list reports nothing wrong. */
export function readiness(health: AdminHealth): Readiness {
  let state: HealthState = 'ok';
  for (const item of health.items) {
    if (SEVERITY[item.status] > SEVERITY[state]) state = item.status;
  }
  const failing = health.items
    .filter((item) => item.status !== 'ok')
    .sort((a, b) => SEVERITY[b.status] - SEVERITY[a.status])
    .map((item) => item.name);
  return { state, failing };
}

export type InviteStatus = 'pending' | 'used' | 'expired';

/** The list has no revoked marker: a revoked invite is not told apart here (see the task report). */
export function inviteStatus(
  invite: { redeemed_at?: string | null; expires_at: string },
  now: number = Date.now(),
): InviteStatus {
  if (invite.redeemed_at) return 'used';
  const expires = Date.parse(invite.expires_at);
  return !Number.isNaN(expires) && expires <= now ? 'expired' : 'pending';
}

/** The name an admin knows a person by; an account with no name is shown by its id alone. */
export function userName(user: { id: string; display_name: string }): string {
  return user.display_name.trim() === '' ? user.id : user.display_name;
}

/** What the sign-in provider last said about a person: it is asked regularly, and a refusal signs them out. */
export function signInCheckText({ state, at }: AdminUser['sign_in_check']): string {
  if (state === 'refused') return `Refused by the provider ${formatDate(at ?? '')}`;
  if (state === 'confirmed') return `Confirmed ${formatDate(at ?? '')}`;
  return 'Not checked';
}

/** One line for a picker option: the name, the "(you)" marker and the id as the secondary detail. */
export function userChoiceLabel(
  user: { id: string; display_name: string },
  isSelf: boolean,
): string {
  const name = userName(user);
  const marked = isSelf ? `${name} (you)` : name;
  return name === user.id ? marked : `${marked} · ${user.id}`;
}
