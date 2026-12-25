import type { AdminActivity } from '$lib/api';

export type ActivityItem = AdminActivity['items'][number];
type Party = ActivityItem['by'];

export const KINDS = ['security', 'sharing', 'admin', 'server'] as const;
export type ActivityKind = (typeof KINDS)[number];

export const KIND_LABELS: Record<ActivityKind, string> = {
  security: 'Sign-ins and security',
  sharing: 'Sharing and public links',
  admin: 'Administration',
  server: 'Server',
};

/** A person or team by name; one that is erased has none any more. */
function named(party: NonNullable<Party>): string {
  return party.name?.trim() || 'Deleted person';
}

const LIMITS: Record<string, string> = {
  signin_ip: 'Too many sign-in attempts',
  invalid_token_ip: 'Too many requests with a wrong sign-in',
  device_grant_ip: 'Too many attempts to connect a device',
  device_approval_session: 'Too many attempts to connect a device',
  device_approval_account: 'Too many attempts to connect a device',
  device_approval_ip: 'Too many attempts to connect a device',
  share_password: 'Too many password attempts on a public link',
  share_token_ip: 'Too many attempts to guess a public link',
  share_mail_account: 'Too many e-mails about shares',
};

const SIGN_INS: Record<string, string> = {
  session_started: 'signed in',
  login_code_issued: 'signed in on a phone',
  identity_rebound: 'connected a new sign-in to their account',
  provider_linked: 'added another way to sign in',
  google_drive_connected: 'connected Google Drive',
  google_drive_disconnected: 'disconnected Google Drive',
};

/** What an administrator or the operator did; `whom` is the person or team, `member` the one in a team. */
const ADMIN_ACTIONS: Record<string, (whom: string, member: string) => string> = {
  role_user: (whom) => `made ${whom} a regular user`,
  role_admin: (whom) => `made ${whom} an administrator`,
  state_active: (whom) => `let ${whom} back in`,
  state_disabled: (whom) => `deactivated ${whom}`,
  quota_limit_set: (whom) => `set a storage limit for ${whom}`,
  quota_limit_default: (whom) => `removed the storage limit of ${whom}`,
  space_limit_set: () => 'set the space limit of a server',
  space_limit_removed: () => 'removed the space limit of a server',
  team_created: (whom) => `created the team ${whom}`,
  team_renamed: (whom) => `renamed the team ${whom}`,
  team_member_set: (whom, member) => `put ${member} into the team ${whom}`,
  team_member_removed: (whom, member) => `took ${member} out of the team ${whom}`,
  deletion_requested: (whom) => `deleted ${whom}`,
  admin_reset: (whom) => `reset the sign-in of ${whom}`,
  invite_created: () => 'created an invite',
  invite_revoked: () => 'revoked an invite',
  data_server_added: () => 'added a data server',
  data_server_revoked: () => 'removed a data server',
  data_server_key_gate_override: () => 'allowed a key change without waiting for a data server',
  storage_machine_added: () => 'added a computer that lends space',
  storage_machine_removed: () => 'removed a computer that lends space',
  storage_lending_allowed: (whom) => `allowed ${whom} to lend space`,
  storage_lending_stopped: (whom) => `stopped ${whom} from lending space`,
  lent_copy_erasing_released: () => 'let lent computers erase old copies again',
  epoch_bumped: () => 'finished a restore from a backup',
  files_restored: (whom) => `restored files of ${whom}`,
  files_imported: (whom) => `imported a folder for ${whom}`,
  media_requeued: () => 'restarted failed previews',
  keys_rewrapped: () => 'moved files to a new encryption key',
};

/** Admin events that happen by themselves. */
const BY_ITSELF: Record<string, string> = {
  data_server_joined: 'A data server was connected',
  storage_machine_joined: 'A computer that lends space was connected',
  keycheck_init: 'The encryption key was checked for the first time',
};

function signIn(who: string, codes: ActivityItem['codes']): string | null {
  if (codes.action === 'account_created') {
    return codes.origin === 'invite' ? `${who} joined with an invite` : `${who} joined`;
  }
  const action = codes.action ?? '';
  const did = Object.hasOwn(SIGN_INS, action) ? SIGN_INS[action] : undefined;
  return did === undefined ? null : `${who} ${did}`;
}

function signedOut(who: string, item: ActivityItem): string {
  if (item.codes.reason === 'provider_refused') {
    const whom = item.about ? named(item.about) : who;
    return `The sign-in provider refused ${whom}, who was signed out everywhere`;
  }
  if (item.codes.reason !== 'user') return `${who} was signed out`;
  return item.codes.scope === 'all' ? `${who} signed out everywhere` : `${who} ended a session`;
}

function limitHit(item: ActivityItem): string {
  const what = LIMITS[item.codes.limit ?? ''] ?? 'Too many requests';
  const by = item.by ? ` by ${named(item.by)}` : '';
  return `${what}${by}${item.address ? ` from ${item.address}` : ''}`;
}

function shared(who: string, item: ActivityItem): string {
  if (!item.about) return `${who} created a public link`;
  const access = { editor: ' (can edit)', viewer: ' (can view)' }[item.codes.role ?? ''] ?? '';
  return `${who} shared an item with ${named(item.about)}${access}`;
}

function unshared(who: string, item: ActivityItem): string {
  if (!item.about) return `${who} removed a public link`;
  if (item.about.id === item.by?.id) return `${who} left an item shared with them`;
  return `${who} stopped sharing an item with ${named(item.about)}`;
}

function administration(item: ActivityItem): string | null {
  const action = item.codes.action ?? '';
  const alone = Object.hasOwn(BY_ITSELF, action) ? BY_ITSELF[action] : undefined;
  if (alone !== undefined) return alone;
  const words = Object.hasOwn(ADMIN_ACTIONS, action) ? ADMIN_ACTIONS[action] : undefined;
  if (words === undefined) return null;
  const who = item.by ? named(item.by) : "The server's operator";
  if (action === 'deletion_requested' && item.by && !item.about) {
    return `${who} deleted their own account`;
  }
  const whom = item.about ? named(item.about) : item.by ? 'themselves' : 'someone';
  return `${who} ${words(whom, item.member ? named(item.member) : 'someone')}`;
}

function known(item: ActivityItem): string | null {
  const who = item.by ? named(item.by) : 'Someone';
  const owner = item.about ? named(item.about) : who;
  switch (item.event) {
    case 'sign_in':
      return signIn(who, item.codes);
    case 'device_approved':
      return `${who} connected a device`;
    case 'device_revoked':
      return `${who} disconnected a device`;
    case 'session_revoked':
      return signedOut(who, item);
    case 'refresh_reuse':
      return `An old sign-in of ${who} was used again, so that session was ended`;
    case 'abuse_trip':
      return limitHit(item);
    case 'share_created':
      return shared(who, item);
    case 'share_revoked':
      return unshared(who, item);
    case 'share_accessed':
      return `A visitor downloaded a file through a public link of ${owner}`;
    case 'file_received':
      return `A visitor uploaded a file through a link of ${owner}`;
    case 'admin_action':
      return administration(item);
    case 'account_deleted':
      return 'An account and its files were erased';
    case 'scrub_mismatch':
      return item.codes.reason === 'missing'
        ? 'The server found a file missing on its disk'
        : 'The server found a damaged file';
    case 'blob_repaired':
      return 'The server repaired a damaged file from a copy';
    default:
      return null;
  }
}

/** One entry in plain words. An event or action newer than this page still gets a sentence, with its code. */
export function sentence(item: ActivityItem): string {
  const text = known(item);
  if (text !== null) return text;
  const code = item.codes.action ?? item.event;
  return item.by ? `${named(item.by)}: other activity (${code})` : `Other activity (${code})`;
}

/** The time range of two date fields in the viewer's time zone; `to` includes its whole day. */
export function dayRange(from: string, to: string): { from?: string; to?: string } {
  const start = (day: string, plus: number) => {
    const midnight = new Date(`${day}T00:00:00`);
    midnight.setDate(midnight.getDate() + plus);
    // An empty field, or a year the browser lets one type and Date does not read.
    return Number.isNaN(midnight.getTime()) ? undefined : midnight.toISOString();
  };
  const [since, until] = [start(from, 0), start(to, 1)];
  return { ...(since ? { from: since } : {}), ...(until ? { to: until } : {}) };
}
