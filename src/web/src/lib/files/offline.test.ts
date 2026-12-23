import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { json } from '../../../tests/support/http';
import { notices } from '$lib/notices';
import { downloadFailureOf } from '../transfer/verifiedRead';
import { parseHttpError } from '../api/errors';
import { noticeIfOffline } from './offline';

const refusal = (reason?: string) => {
  const body = { code: 'content_unavailable', title: 'Content unavailable', status: 404, reason };
  return { body, response: json(body, 404) };
};

describe('a file whose computers are off (AZ-4752 AC-2)', () => {
  beforeEach(() => (notices.items = []));
  afterEach(() => vi.unstubAllGlobals());

  it('is told beside the failed download, and nothing else is', async () => {
    // Arrange
    const answers = [
      refusal('holders_offline').response,
      refusal().response,
      new Response('x', { status: 206 }),
      new Response('<html>', { status: 502 }),
    ];

    // Act
    const told: string[][] = [];
    for (const answer of answers) {
      vi.stubGlobal('fetch', async () => answer);
      await noticeIfOffline('f1', null, 'film.mkv');
      told.push(notices.items.map((notice) => notice.title));
      notices.items = [];
    }

    // Assert
    expect(told).toEqual([['"film.mkv" cannot be opened now'], [], [], []]);
  });

  it('is a failure of its own for a download the app runs', () => {
    // Arrange
    const errors = [refusal('holders_offline'), refusal()].map(({ body, response }) =>
      parseHttpError(response, body),
    );

    // Act
    const failures = errors.map(downloadFailureOf);

    // Assert
    expect(failures).toEqual(['HoldersOffline', 'NotFound']);
  });
});
