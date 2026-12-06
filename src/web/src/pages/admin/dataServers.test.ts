import { describe, expect, it } from 'vitest';
import {
  canRevoke,
  canRotate,
  confirmedKeysText,
  formatWhen,
  highestConfirmedKey,
  missingNames,
  parseKeyId,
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
  it('starts at the newest key a live server confirmed, ignoring revoked servers', () => {
    // Arrange
    const servers = [
      server('a', 'A', { confirmed_key_ids: [1, 2] }),
      server('b', 'B', { confirmed_key_ids: [9], state: 'revoked' }),
      server('c', 'C', { confirmed_key_ids: [] }),
    ];

    // Act / Assert
    expect(highestConfirmedKey(servers)).toBe(2);
    expect(highestConfirmedKey([server('c', 'C')])).toBeNull();
  });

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
