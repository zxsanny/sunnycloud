import { describe, expect, it, vi } from 'vitest';
import { FakeSocket } from '../../../tests/support/fakeSocket';
import { encodeWatchDataServers, type DataServerRowFrame } from '.';
import {
  connectLive,
  frame,
  hello,
  hex,
  installClientHooks,
  rig,
  settle,
  subscribeHex,
} from './client.test-support';

installClientHooks();

const watches = `send ${hex(encodeWatchDataServers(true))}`;
const stops = `send ${hex(encodeWatchDataServers(false))}`;

describe('the realtime client: the admin page watches the data servers (AZ-4554)', () => {
  it('starts the watch after Subscribe, hands each pushed row to the page, and stops when the page leaves', async () => {
    // Arrange
    const r = rig();
    const rows: DataServerRowFrame['server'][] = [];
    const sentBeforeLive = r.client.watchDataServers((server) => rows.push(server));

    // Act
    const socket = await connectLive(r);
    socket.deliver(frame('data_server_row_active'));
    await settle();
    const sentWhenLeaving = r.client.watchDataServers(null);

    // Assert
    expect(sentBeforeLive).toBe(false);
    expect(r.log).toEqual([
      'loadHead',
      'loadListing',
      `send ${subscribeHex(1n, 100n)}`,
      watches,
      stops,
    ]);
    expect(rows).toMatchObject([
      { name: 'zxstation', state: 'enrolled', confirmed_key_ids: [1, 2] },
    ]);
    expect(sentWhenLeaving).toBe(true);
  });

  it('asks the server to look at once when the page asks again on a live socket', async () => {
    // Arrange
    const r = rig();
    const listener = vi.fn();
    r.client.watchDataServers(listener);
    await connectLive(r);
    r.log.length = 0;

    // Act
    const sent = r.client.watchDataServers(listener);

    // Assert
    expect(sent).toBe(true);
    expect(r.log).toEqual([watches]);
  });

  it('starts the watch again on the next connection', async () => {
    // Arrange
    const r = rig();
    r.client.watchDataServers(vi.fn());
    const first = await connectLive(r);
    r.log.length = 0;

    // Act
    first.serverClose(1006);
    await vi.advanceTimersByTimeAsync(1000);
    FakeSocket.last.open();
    FakeSocket.last.deliver(hello());
    await settle();

    // Assert
    expect(r.log).toContain(watches);
  });

  it('drops a row that arrives when no page watches', async () => {
    // Arrange
    const r = rig();
    const listener = vi.fn();
    r.client.watchDataServers(listener);
    const socket = await connectLive(r);
    r.client.watchDataServers(null);

    // Act
    socket.deliver(frame('data_server_row_waiting'));
    await settle();

    // Assert
    expect(listener).not.toHaveBeenCalled();
    expect(r.client.state).toBe('live');
  });
});
