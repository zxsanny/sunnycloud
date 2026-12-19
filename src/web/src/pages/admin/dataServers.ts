import type { DataServerKeyGate, DataServerList } from '$lib/api';
import { formatDateTime } from '$lib/format';

export type DataServer = DataServerList['items'][number];
export type DataServerState = DataServer['state'];

export const STATE_TEXT: Record<DataServerState, string> = {
  waiting_for_join: 'Waiting for join',
  enrolled: 'Active',
  revoked: 'Revoked',
};

/** `5 Dec 2026, 10:30` from an RFC 3339 time; a missing time is `fallback`, an unreadable one too. */
export function formatWhen(iso: string | null | undefined, fallback = 'Never'): string {
  return formatDateTime(iso) || fallback;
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

/** `servers` with `pushed` in place of the row of its id, or added at the end when the list has no such row. */
export function withPushed(servers: readonly DataServer[], pushed: DataServer): DataServer[] {
  const at = servers.findIndex((server) => server.id === pushed.id);
  return at === -1 ? [...servers, pushed] : servers.with(at, pushed);
}

/**
 * A REST answer with the rows pushed while it was on its way (oldest first): a pushed row is never older than the
 * answer, and a later push of a server wins over an earlier one.
 */
export function mergePushed(
  answer: readonly DataServer[],
  pushed: readonly DataServer[],
): DataServer[] {
  return pushed.reduce(withPushed, [...answer]);
}

/**
 * What the key gate depends on: each server's state, re-enrolment mark and confirmed keys. A pushed last contact
 * leaves it equal, so the gate is not read again for it.
 */
export function gateSignature(servers: readonly DataServer[]): string {
  return servers
    .map((server) =>
      [
        server.id,
        server.state,
        server.needs_new_enrolment,
        [...server.confirmed_key_ids].sort((a, b) => a - b).join(','),
      ].join('|'),
    )
    .sort()
    .join(';');
}
