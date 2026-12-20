import { describe, expect, it, vi } from 'vitest';
import type { DriveImportFrame } from '.';
import {
  connectLive,
  frame,
  installClientHooks,
  rig,
  settle,
  subscribeHex,
} from './client.test-support';

installClientHooks();

describe('the realtime client: the import page hears the Google Drive import (AZ-4725)', () => {
  it('hands each pushed DriveImport to the page without asking the server for anything', async () => {
    // Arrange
    const r = rig();
    const heard: DriveImportFrame[] = [];
    r.client.followDriveImport((progress) => heard.push(progress));

    // Act
    const socket = await connectLive(r);
    socket.deliver(frame('drive_import_running'));
    socket.deliver(frame('drive_import_failed_reconnect'));
    await settle();

    // Assert
    expect(r.log).toEqual(['loadHead', 'loadListing', `send ${subscribeHex(1n, 100n)}`]);
    expect(heard.map((progress) => [progress.state, progress.filesDone])).toEqual([
      ['running', 4],
      ['failed', 4],
    ]);
  });

  it('drops a DriveImport when no page listens, and stays live', async () => {
    // Arrange
    const r = rig();
    const listener = vi.fn();
    r.client.followDriveImport(listener);
    const socket = await connectLive(r);
    r.client.followDriveImport(null);

    // Act
    socket.deliver(frame('drive_import_running'));
    await settle();

    // Assert
    expect(listener).not.toHaveBeenCalled();
    expect(r.client.state).toBe('live');
  });
});
