import { describe, expect, it, vi } from 'vitest';
import { FakeSocket } from '../../../tests/support/fakeSocket';
import {
  sharedChangeBytes,
  sharedGoneBytes,
  sharedOpenedBytes,
} from '../../../tests/support/realtimeFrames';
import { encodeCloseShared, encodeOpenShared } from '.';
import {
  connectLive,
  hello,
  hex,
  installClientHooks,
  rig,
  settle,
  subscribeHex,
} from './client.test-support';

installClientHooks();

const SHARE = '0190eeee-0000-7000-8000-000000000001';
const FOLDER = '0190eeee-0000-7000-8000-0000000000f1';
const OTHER = '0190eeee-0000-7000-8000-0000000000f2';
const ITEM = '0190eeee-0000-7000-8000-0000000000a1';
const opens = (folder: string) => `send ${hex(encodeOpenShared(SHARE, folder))}`;

describe('the realtime client: a shared folder on the page', () => {
  it('subscribes, then names the folder, and reads the listing only when the server follows it', async () => {
    // Arrange
    const r = rig();
    r.client.follow({ shareId: SHARE, folderId: FOLDER });

    // Act
    const socket = await connectLive(r);
    const beforeOpened = [...r.log];
    socket.deliver(sharedOpenedBytes(FOLDER));
    await settle();

    // Assert
    expect(beforeOpened).toEqual(['loadHead', `send ${subscribeHex(1n, 100n)}`, opens(FOLDER)]);
    expect(r.log.slice(beforeOpened.length)).toEqual(['loadListing']);
  });

  it('names the next folder at once, drops late frames of the one before, and closes when none is left', async () => {
    // Arrange
    const r = rig();
    r.client.follow({ shareId: SHARE, folderId: FOLDER });
    const socket = await connectLive(r);
    r.log.length = 0;

    // Act
    r.client.follow({ shareId: SHARE, folderId: OTHER });
    socket.deliver(sharedOpenedBytes(FOLDER));
    socket.deliver(sharedGoneBytes(FOLDER, ITEM, 7));
    socket.deliver(sharedChangeBytes(OTHER, { seq: 8, nodeId: ITEM, name: 'a.txt' }));
    r.client.follow(null);
    socket.deliver(sharedGoneBytes(OTHER, ITEM, 9));
    await settle();

    // Assert
    expect(r.log).toEqual([opens(OTHER), `send ${hex(encodeCloseShared(OTHER))}`]);
    expect(r.shared).toMatchObject([{ type: 'sharedChange', folderId: OTHER, seq: 8n }]);
  });

  it('names the folder again on the next connection', async () => {
    // Arrange
    const r = rig();
    r.client.follow({ shareId: SHARE, folderId: FOLDER });
    const first = await connectLive(r);
    r.log.length = 0;

    // Act
    first.serverClose(1006);
    await vi.advanceTimersByTimeAsync(1000);
    FakeSocket.last.open();
    FakeSocket.last.deliver(hello());
    await settle();

    // Assert
    expect(r.log).toContain(opens(FOLDER));
  });

  it('connects again when the listing cannot be read after the server follows the folder', async () => {
    // Arrange
    const r = rig();
    r.client.follow({ shareId: SHARE, folderId: FOLDER });
    const socket = await connectLive(r);
    r.handlers.listed = false;

    // Act
    socket.deliver(sharedOpenedBytes(FOLDER));
    await settle();

    // Assert
    expect(r.client.state).toBe('reconnecting');
  });

  it('forgets the folder when the page leaves', async () => {
    // Arrange
    const r = rig();
    r.client.follow({ shareId: SHARE, folderId: FOLDER });
    await connectLive(r);
    r.client.stop();
    r.log.length = 0;

    // Act
    await connectLive(r);

    // Assert
    expect(r.log).toEqual(['loadHead', 'loadListing', `send ${subscribeHex(1n, 100n)}`]);
  });
});
