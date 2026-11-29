import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { account, json, stubServer } from '../../../tests/support/http';
import { session } from './session.svelte';

beforeEach(() => {
  session.status = 'idle';
  session.account = null;
});
afterEach(() => vi.unstubAllGlobals());

describe('the session profile', () => {
  it('shares one read between callers that ask at the same time', async () => {
    // Arrange
    const { calls } = stubServer({ 'GET /api/v1/accounts/me': json(account) });

    // Act
    await Promise.all([session.load(), session.load()]);

    // Assert
    expect(calls).toHaveLength(1);
    expect(session.status).toBe('ready');
    expect(session.account?.display_name).toBe('Marta Hryn');
  });

  it('discards a read that was in flight when sign-out finished', async () => {
    // Arrange
    let answer: (response: Response) => void = () => {};
    stubServer({
      'GET /api/v1/accounts/me': () => new Promise<Response>((resolve) => (answer = resolve)),
      'DELETE /api/v1/sessions/current': new Response(null, { status: 204 }),
    });
    const reading = session.load();
    await vi.waitFor(() => expect(session.status).toBe('loading'));

    // Act
    const signedOut = await session.signOut();
    answer(json(account));
    await reading;

    // Assert
    expect(signedOut).toBe(true);
    expect(session.status).toBe('signed-out');
    expect(session.account).toBeNull();
  });

  it('reads again after a sign-out, unaffected by the read it discarded', async () => {
    // Arrange
    let answer: (response: Response) => void = () => {};
    let first = true;
    const { calls } = stubServer({
      'GET /api/v1/accounts/me': () => {
        if (!first) return json({ ...account, display_name: 'Oleh' });
        first = false;
        return new Promise<Response>((resolve) => (answer = resolve));
      },
      'DELETE /api/v1/sessions/current': new Response(null, { status: 204 }),
    });
    const stale = session.load();
    await vi.waitFor(() => expect(session.status).toBe('loading'));
    await session.signOut();

    // Act
    const fresh = session.load();
    answer(json(account));
    await Promise.all([stale, fresh]);

    // Assert
    expect(calls.filter((call) => call.method === 'GET')).toHaveLength(2);
    expect(session.account?.display_name).toBe('Oleh');
    expect(session.status).toBe('ready');
  });
});
