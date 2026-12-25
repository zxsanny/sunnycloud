import { describe, expect, it } from 'vitest';
import { dayRange, sentence, type ActivityItem } from './activity';

const ANNA = { id: 'a', name: 'Anna' };
const BORIS = { id: 'b', name: 'Boris' };
const FAMILY = { id: 'f', name: 'Family' };
const GONE = { id: 'g', name: null };

const item = (event: string, over: Partial<ActivityItem> = {}): ActivityItem => ({
  id: 1,
  at: '2026-12-25T10:00:00Z',
  event,
  by: null,
  about: null,
  member: null,
  codes: {},
  count: null,
  address: null,
  ...over,
});
const admin = (action: string, over: Partial<ActivityItem> = {}) =>
  item('admin_action', { codes: { action }, ...over });

describe('sentence', () => {
  it.each<[string, ActivityItem]>([
    ['Anna signed in', item('sign_in', { by: ANNA, codes: { action: 'session_started' } })],
    [
      'Boris joined with an invite',
      item('sign_in', { by: BORIS, codes: { action: 'account_created', origin: 'invite' } }),
    ],
    [
      'Anna shared an item with Boris (can edit)',
      item('share_created', { by: ANNA, about: BORIS, codes: { role: 'editor' } }),
    ],
    ['Anna created a public link', item('share_created', { by: ANNA })],
    ['Anna removed a public link', item('share_revoked', { by: ANNA })],
    ['Anna stopped sharing an item with Boris', item('share_revoked', { by: ANNA, about: BORIS })],
    ['Boris left an item shared with them', item('share_revoked', { by: BORIS, about: BORIS })],
    [
      'A visitor downloaded a file through a public link of Anna',
      item('share_accessed', { about: ANNA }),
    ],
    [
      'Too many password attempts on a public link from 203.0.113.7',
      item('abuse_trip', { codes: { limit: 'share_password' }, address: '203.0.113.7' }),
    ],
    [
      'The sign-in provider refused Boris, who was signed out everywhere',
      item('session_revoked', { about: BORIS, codes: { reason: 'provider_refused' } }),
    ],
    ['Anna deactivated Boris', admin('state_disabled', { by: ANNA, about: BORIS })],
    [
      'Anna put Boris into the team Family',
      admin('team_member_set', { by: ANNA, about: FAMILY, member: BORIS }),
    ],
    ['Anna deleted Deleted person', admin('deletion_requested', { by: ANNA, about: GONE })],
    ['Boris deleted their own account', admin('deletion_requested', { by: BORIS })],
    ["The server's operator restored files of Boris", admin('files_restored', { about: BORIS })],
    ['A data server was connected', admin('data_server_joined')],
  ])('%s', (expected, entry) => {
    expect(sentence(entry)).toBe(expected);
  });

  it('gives an event, an action or a code it does not know a general sentence', () => {
    const unknown = [
      item('something_new'),
      item('sign_in', { by: ANNA, codes: { action: 'constructor' } }),
      admin('something_new', { by: ANNA }),
    ];

    expect(unknown.map(sentence)).toEqual([
      'Other activity (something_new)',
      'Anna: other activity (constructor)',
      'Anna: other activity (something_new)',
    ]);
  });
});

describe('dayRange', () => {
  it('covers whole days of the viewer, the last one included', () => {
    const range = dayRange('2026-12-24', '2026-12-31');

    expect(range).toEqual({
      from: new Date(2026, 11, 24).toISOString(),
      to: new Date(2027, 0, 1).toISOString(),
    });
    expect(dayRange('', '')).toEqual({});
    expect(dayRange('202612-01-01', '')).toEqual({});
  });
});
