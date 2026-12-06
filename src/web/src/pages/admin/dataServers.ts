import type { DataServerKeyGate, DataServerList } from '$lib/api';

export type DataServer = DataServerList['items'][number];
export type DataServerState = DataServer['state'];

export const STATE_TEXT: Record<DataServerState, string> = {
  waiting_for_join: 'Waiting for join',
  enrolled: 'Active',
  revoked: 'Revoked',
};

/** The one date-and-time shape the page uses for a last contact and for a join code expiry. */
const WHEN = new Intl.DateTimeFormat('en-GB', { dateStyle: 'medium', timeStyle: 'short' });

/** `5 Dec 2026, 10:30` from an RFC 3339 time; a missing time is `fallback`, an unreadable one too. */
export function formatWhen(iso: string | null | undefined, fallback = 'Never'): string {
  if (!iso) return fallback;
  const at = new Date(iso);
  return Number.isNaN(at.getTime()) ? fallback : WHEN.format(at);
}

/** The key ids a data server confirmed, as one line; none is said in words. */
export function confirmedKeysText(server: Pick<DataServer, 'confirmed_key_ids'>): string {
  const ids = [...server.confirmed_key_ids].sort((a, b) => a - b);
  return ids.length === 0 ? 'None' : ids.join(', ');
}

/** A revoked server has no actions; a rotation needs a server that enrolled. */
export function canRotate(server: Pick<DataServer, 'state'>): boolean {
  return server.state === 'enrolled';
}

export function canRevoke(server: Pick<DataServer, 'state'>): boolean {
  return server.state !== 'revoked';
}

/** The newest master key any live data server confirmed: where the key gate starts; none when no server confirmed one. */
export function highestConfirmedKey(servers: readonly DataServer[]): number | null {
  let highest: number | null = null;
  for (const server of servers) {
    if (server.state === 'revoked') continue;
    for (const id of server.confirmed_key_ids) {
      if (highest === null || id > highest) highest = id;
    }
  }
  return highest;
}

/** The names of the data servers the gate says have not confirmed the key; an id the list does not know is shown as the id. */
export function missingNames(
  gate: Pick<DataServerKeyGate, 'missing'>,
  servers: readonly DataServer[],
): string[] {
  return gate.missing.map((id) => servers.find((server) => server.id === id)?.name ?? id);
}

export type KeyParse = { ok: true; key: number } | { ok: false };

/** A master key id typed by the admin: a whole number, nothing else. */
export function parseKeyId(text: string): KeyParse {
  const typed = text.trim();
  if (!/^\d{1,9}$/.test(typed)) return { ok: false };
  return { ok: true, key: Number(typed) };
}
