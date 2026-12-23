import { describe, expect, it } from 'vitest';
import {
  canRevoke,
  canRotate,
  confirmedKeysText,
  formatWhen,
  gateSignature,
  mergePushed,
  missingNames,
  parseKeyId,
  withPushed,
  type DataServer,
} from './dataServers';

const server = (id: string, name: string, over: Partial<DataServer> = {}): DataServer => ({
  id,
  name,
  state: 'enrolled',
  added_at: '2026-12-01T09:00:00Z',
  confirmed_key_ids: [],
  needs_new_enrolment: false,
  ...over,
});

describe('data server view rules (AC-2, AC-3)', () => {
  it('writes the confirmed key ids in order, and says none in words', () => {
    // Act
    const lines = [
      confirmedKeysText({ confirmed_key_ids: [3, 1, 2] }),
      confirmedKeysText({ confirmed_key_ids: [] }),
    ];

    // Assert
    expect(lines).toEqual(['1, 2, 3', 'None']);
  });

  it('writes a last contact as a date and time, and a missing one as Never', () => {
    // Act
    const written = formatWhen('2026-12-05T10:30:00Z');

    // Assert
    expect(written).toMatch(/Dec 2026/);
    expect([formatWhen(null), formatWhen(undefined), formatWhen('not a time')]).toEqual([
      'Never',
      'Never',
      'Never',
    ]);
  });

  it('allows rotation only for an enrolled server and revoke for any server not revoked', () => {
    // Act
    const rules = (['waiting_for_join', 'enrolled', 'revoked'] as const).map((state) => [
      canRotate({ state }),
      canRevoke({ state }),
    ]);

    // Assert
    expect(rules).toEqual([
      [false, true],
      [true, true],
      [false, false],
    ]);
  });
});

describe('master key gate rules (AC-4)', () => {
  it('names the missing servers, and shows an id the list does not know as the id', () => {
    // Arrange
    const servers = [server('a', 'Garage'), server('b', 'Office')];

    // Act
    const names = missingNames({ missing: ['b', 'zz'] }, servers);

    // Assert
    expect(names).toEqual(['Office', 'zz']);
  });

  it.each([
    ['3', true],
    [' 12 ', true],
    ['0', true],
    ['', false],
    ['-1', false],
    ['1.5', false],
    ['abc', false],
    ['12345678901', false],
  ])('reads %j as a key id: %s', (text, ok) => {
    // Act
    const parsed = parseKeyId(text);

    // Assert
    expect(parsed.ok).toBe(ok);
  });
});

describe('pushed data server rows (AZ-4554)', () => {
  it('puts a pushed row in place of its row and adds a server the list does not have', () => {
    // Arrange
    const list = [server('a', 'One'), server('b', 'Two')];

    // Act
    const replaced = withPushed(list, server('b', 'Two', { state: 'revoked' }));
    const added = withPushed(list, server('c', 'Three'));

    // Assert
    expect(replaced.map((row) => [row.id, row.state])).toEqual([
      ['a', 'enrolled'],
      ['b', 'revoked'],
    ]);
    expect(added.map((row) => row.id)).toEqual(['a', 'b', 'c']);
    expect(list[1]?.state).toBe('enrolled');
  });

  it('keeps a row pushed while the REST answer was on its way over the row of the answer', () => {
    // Arrange
    const answer = [server('a', 'One'), server('b', 'Two')];
    const pushed = [
      server('b', 'Two', { last_contact_at: '2026-12-19T09:00:00Z' }),
      server('b', 'Two', { last_contact_at: '2026-12-19T10:00:00Z' }),
    ];

    // Act
    const merged = mergePushed(answer, pushed);

    // Assert
    expect(merged.map((row) => row.last_contact_at ?? null)).toEqual([
      null,
      '2026-12-19T10:00:00Z',
    ]);
  });

  it('changes the gate signature on a state, mark or key change and not on a last contact', () => {
    // Arrange
    const list = [server('a', 'One', { confirmed_key_ids: [2, 1] })];
    const before = gateSignature(list);

    // Act
    const contact = gateSignature([{ ...list[0]!, last_contact_at: '2026-12-19T10:00:00Z' }]);
    const keys = gateSignature([{ ...list[0]!, confirmed_key_ids: [1, 2, 3] }]);
    const state = gateSignature([{ ...list[0]!, state: 'revoked' }]);
    const mark = gateSignature([{ ...list[0]!, needs_new_enrolment: true }]);

    // Assert
    expect(contact).toBe(before);
    expect(new Set([before, keys, state, mark]).size).toBe(4);
  });
});
