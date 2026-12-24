import { cleanup, render, screen, waitFor } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { IDBFactory, IDBKeyRange } from 'fake-indexeddb';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { problem } from '../../tests/support/http';
import { inProcessWorker } from '../../tests/support/inProcessWorker';
import { LINK_TOKEN, LinkServer } from '../../tests/support/linkServer';
import { App } from '../app';
import { api } from '$lib/api';
import { navigate } from '$lib/router';
import { session } from '$lib/session';

function open(server: LinkServer) {
  vi.stubGlobal('fetch', server.fetch);
  vi.stubGlobal('Worker', function () {
    return inProcessWorker(server).connect();
  });
  navigate(`/s/${LINK_TOKEN}`, { replace: true });
  return render(App);
}

const pick = async (...files: File[]) =>
  userEvent.upload(await screen.findByLabelText('Files to send'), files);

beforeEach(() => {
  session.status = 'idle';
  session.account = null;
  api.setErrorHandler(() => {});
  vi.stubGlobal('indexedDB', new IDBFactory());
  vi.stubGlobal('IDBKeyRange', IDBKeyRange);
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  history.replaceState(null, '', '/');
});

describe('the page of a link that takes files', () => {
  it('shows the folder, the space and the end of the link, and takes the token out of the address', async () => {
    // Act
    open(new LinkServer());

    // Assert
    expect(await screen.findByRole('heading', { name: 'Send files to Wedding' })).toBeVisible();
    expect(screen.getByText('10.0 GB left · Open until 30 Dec 2026')).toBeVisible();
    expect(screen.getByRole('button', { name: 'Choose files' })).toBeEnabled();
    expect(location.href).not.toContain(LINK_TOKEN);
  });

  it('says of every file that it was received, and counts the space down', async () => {
    // Arrange
    const server = new LinkServer();
    server.bytesLeft = 1000;
    open(server);

    // Act
    await pick(new File(['x'.repeat(400)], 'a.txt'), new File(['y'.repeat(100)], 'b.txt'));

    // Assert
    expect(await screen.findByText('2 of 2 received')).toBeVisible();
    expect(screen.getByText('Received · 400 B')).toBeVisible();
    expect(screen.getByText(/^500 B left/)).toBeVisible();
    expect(server.received).toEqual(['a.txt', 'b.txt']);
  });

  it('says why a file failed and sends it on "Try again"', async () => {
    // Arrange
    const server = new LinkServer();
    server.intercept = (route) =>
      route.startsWith('PUT /staged') ? problem(507, 'cannot_receive') : undefined;
    open(server);
    await pick(new File(['x'], 'a.txt'));
    await screen.findByText('Not sent: Files cannot be received right now. Try again later.');
    server.intercept = () => undefined;

    // Act
    await userEvent.click(screen.getByRole('button', { name: 'Try again: a.txt' }));

    // Assert
    expect(await screen.findByText('1 of 1 received')).toBeVisible();
  });

  it('does not send a file that is larger than the space left', async () => {
    // Arrange
    const server = new LinkServer();
    server.bytesLeft = 10;
    open(server);

    // Act
    await pick(new File(['x'.repeat(11)], 'big.txt'), new File(['x'], 'a.txt'));

    // Assert
    expect(
      await screen.findByText('Not sent, larger than the space left in this link: big.txt.'),
    ).toBeVisible();
    await waitFor(() => expect(server.received).toEqual(['a.txt']));
  });

  it('becomes the "not available" page when the link ends during an upload', async () => {
    // Arrange
    const server = new LinkServer();
    open(server);
    await pick(new File(['x'], 'a.txt'));
    await screen.findByText('1 of 1 received');
    server.ended = true;

    // Act
    await pick(new File(['y'], 'b.txt'));

    // Assert
    expect(await screen.findByRole('heading', { name: "This link isn't available" })).toBeVisible();
    expect(screen.getByText('1 file arrived before the link ended.')).toBeVisible();
    expect(screen.queryByLabelText('Files to send')).not.toBeInTheDocument();
  });
});
