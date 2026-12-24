import { IDBFactory } from 'fake-indexeddb';
import { describe, expect, it, vi } from 'vitest';
import { MIB, patternFile, sameBytes } from '../../../tests/support/files';
import { problem } from '../../../tests/support/http';
import { inProcessWorker, pageApi } from '../../../tests/support/inProcessWorker';
import { LINK_TOKEN, LinkServer } from '../../../tests/support/linkServer';
import { LinkTransfer, recordOwnerOf } from './linkTransfer.svelte';
import { ResumeStore } from './resume';
import { installResumeHooks, settle } from './service.resume.test-support';

installResumeHooks();

const LARGE = 10 * MIB + 123;
const small = (name: string) => new File([name], name);

/** The browser of a visitor (one IndexedDB) and the link; a visit is a page with its own Worker. */
async function world() {
  const server = new LinkServer();
  const idb = new IDBFactory();
  const records = new ResumeStore(vi.fn(), () => idb);
  const recordOwner = (await recordOwnerOf(LINK_TOKEN)) as string;
  const onended = vi.fn();
  const onlocked = vi.fn();
  const visit = async () => {
    const uploads = new LinkTransfer({
      api: pageApi(server),
      connect: inProcessWorker(server).connect,
      batchRetryMs: 0,
      waitMs: 0,
      resume: records,
      token: LINK_TOKEN,
      recordOwner,
      onended,
      onlocked,
    });
    await uploads.loadStopped();
    return uploads;
  };
  return { server, records, recordOwner, onended, onlocked, visit };
}

const states = (uploads: LinkTransfer) => uploads.jobs.map((job) => job.state);

describe('uploads through a link', () => {
  it('sends small and large files, each with its own row, and names no folder', async () => {
    // Arrange
    const { server, visit } = await world();
    const uploads = await visit();
    const large = patternFile(LARGE, 'film.mp4');

    // Act
    await uploads.sendFiles([small('a.txt'), small('b.txt'), large]);
    await settle(uploads);

    // Assert
    expect(states(uploads)).toEqual(['done', 'done', 'done']);
    expect(server.received.sort()).toEqual(['a.txt', 'b.txt', 'film.mp4']);
    const node = server.inner.nodes.find((item) => item.name === 'film.mp4');
    const sent = server.inner.contents.get(node?.nodeId ?? '');
    expect(sameBytes(sent, new Uint8Array(await large.arrayBuffer()))).toBe(true);
  });

  it.each([
    ['a small file', () => small('a.txt'), 'PUT /staged-uploads/:id'],
    ['the save of a small file', () => small('a.txt'), 'POST /commits:batch'],
    ['the start of a large file', () => patternFile(LARGE, 'f.bin'), 'POST /uploads'],
    ['the save of a large file', () => patternFile(LARGE, 'f.bin'), 'POST /commits'],
  ])('goes on by itself after a lost connection: %s', async (_name, file, lost) => {
    // Arrange
    const { server, visit } = await world();
    const uploads = await visit();
    let failures = 5;
    server.intercept = (route) =>
      route === lost && (failures -= 1) >= 0 ? new TypeError('no connection') : undefined;

    // Act
    await uploads.sendFiles([file()]);
    await vi.waitFor(() => expect(states(uploads)).toEqual(['done']), { timeout: 15_000 });

    // Assert
    expect(server.received).toHaveLength(1);
  });

  it('waits while every place of the link is taken, and then sends', async () => {
    // Arrange
    const { server, visit } = await world();
    const uploads = await visit();
    let taken = 4;
    server.intercept = (route) =>
      route === 'POST /uploads' && (taken -= 1) >= 0
        ? problem(409, 'session_cap_exceeded')
        : undefined;

    // Act
    await uploads.sendFiles([patternFile(LARGE, 'f.bin')]);
    await vi.waitFor(() => expect(states(uploads)).toEqual(['done']), { timeout: 15_000 });

    // Assert
    expect(server.received).toEqual(['f.bin']);
  });

  it('saves a file once when the answer of its save was lost', async () => {
    // Arrange
    const { server, visit } = await world();
    const uploads = await visit();
    const fetch = server.fetch;
    let lost = false;
    const lossy = async (request: Request) => {
      const answer = await fetch(request);
      if (!lost && request.url.endsWith('/commits')) {
        lost = true;
        throw new TypeError('no connection');
      }
      return answer;
    };
    Object.assign(server, { fetch: lossy });

    // Act
    await uploads.sendFiles([patternFile(LARGE, 'f.bin')]);
    await vi.waitFor(() => expect(states(uploads)).toEqual(['done']), { timeout: 15_000 });

    // Assert
    expect(lost).toBe(true);
    expect(server.received).toEqual(['f.bin']);
  });

  it.each([
    ['the server is away', () => problem(502, 'internal')],
    ['the password is asked again', () => problem(401, 'password_required')],
  ])('saves small files once when the answer was lost and then %s', async (_name, refusal) => {
    // Arrange
    const { server, onlocked, visit } = await world();
    const uploads = await visit();
    onlocked.mockImplementation(() => setTimeout(() => uploads.unlocked(), 0));
    const fetch = server.fetch;
    let refusals = 6;
    let saved = false;
    const lossy = async (request: Request) => {
      if (!request.url.endsWith('/commits:batch')) return fetch(request);
      if (saved && (refusals -= 1) >= 0) return refusal();
      const answer = await fetch(request);
      if (saved) return answer;
      saved = true;
      throw new TypeError('no connection');
    };
    Object.assign(server, { fetch: lossy });

    // Act
    await uploads.sendFiles([small('a.txt'), small('b.txt')]);
    await vi.waitFor(() => expect(states(uploads)).toEqual(['done', 'done']), { timeout: 15_000 });

    // Assert
    expect(refusals).toBeLessThan(0);
    expect(server.received).toEqual(['a.txt', 'b.txt']);
  });

  it('says at once that nothing can be received when the disk fills during a large file', async () => {
    // Arrange
    const { server, visit } = await world();
    const uploads = await visit();
    server.intercept = (route) =>
      route === 'PUT /uploads/:id/blocks/:n' ? problem(507, 'cannot_receive') : undefined;

    // Act
    await uploads.sendFiles([patternFile(LARGE, 'f.bin')]);
    await settle(uploads);

    // Assert
    expect(uploads.jobs[0]?.errorText).toBe('Files cannot be received right now. Try again later.');
  });

  it('sends a file once when the visitor tries again before its old wait is over', async () => {
    // Arrange
    const { server, visit } = await world();
    const uploads = await visit();
    let refusals = 1;
    server.intercept = (route) =>
      route === 'POST /uploads' && (refusals -= 1) >= 0 ? problem(429, 'rate_limited') : undefined;
    const timers: (() => void)[] = [];
    const spy = vi.spyOn(globalThis, 'setTimeout');
    spy.mockImplementation(((run: () => void) => timers.push(run)) as never);
    await uploads.sendFiles([patternFile(LARGE, 'f.bin')]);
    await vi.waitFor(() => expect(uploads.jobs[0]?.note).toContain('free place'), {
      interval: 1,
    });
    spy.mockRestore();
    uploads.suspend();

    // Act
    uploads.retryUpload(uploads.jobs[0]?.id ?? '');
    for (const run of timers) run();
    await settle(uploads);

    // Assert
    expect(states(uploads)).toEqual(['done']);
    expect(server.received).toEqual(['f.bin']);
  });

  it('continues a large file in a later visit, and keeps no token in the browser', async () => {
    // Arrange
    const { server, records, recordOwner, visit } = await world();
    const first = await visit();
    let blocks = 0;
    server.intercept = (route) =>
      route === 'PUT /uploads/:id/blocks/:n' && (blocks += 1) > 2
        ? problem(503, 'internal')
        : undefined;
    await first.sendFiles([patternFile(LARGE, 'film.mp4')]);
    await vi.waitFor(() => expect(server.inner.blockLog.length).toBeGreaterThan(0), {
      timeout: 15_000,
    });
    await vi.waitFor(async () => expect(await records.list(recordOwner)).toHaveLength(1));
    first.suspend();
    const stored = JSON.stringify([recordOwner, await records.list(recordOwner)]);
    server.intercept = () => undefined;

    // Act
    const second = await visit();
    const reopened = states(second);
    await second.sendFiles([patternFile(LARGE, 'film.mp4')]);
    await vi.waitFor(() => expect(states(second)).toEqual(['done']), { timeout: 15_000 });

    // Assert
    expect(reopened).toEqual(['stopped']);
    expect(server.received).toEqual(['film.mp4']);
    const sentTwice = server.inner.blockLog.length - Math.ceil(LARGE / (2 * MIB));
    expect(sentTwice).toBe(0);
    expect(stored).not.toContain(LINK_TOKEN);
    expect(await records.list(recordOwner)).toEqual([]);
  });

  it('ends once when the link ends, sends nothing more and forgets its records', async () => {
    // Arrange
    const { server, records, recordOwner, onended, visit } = await world();
    const uploads = await visit();
    server.intercept = (route) => {
      if (route === 'PUT /uploads/:id/blocks/:n') server.ended = true;
      return undefined;
    };

    // Act
    await uploads.sendFiles([patternFile(LARGE, 'a.bin'), patternFile(LARGE, 'b.bin')]);
    await vi.waitFor(() => expect(onended).toHaveBeenCalled(), { timeout: 15_000 });

    // Assert
    expect(onended).toHaveBeenCalledTimes(1);
    expect(server.received).toEqual([]);
    expect(server.routes.filter((route) => route === 'POST /uploads')).toHaveLength(1);
    await vi.waitFor(async () => expect(await records.list(recordOwner)).toEqual([]));
  });

  it.each([
    ['upload_link_full', 507, 'It does not fit into the space that is left in this link.'],
    ['cannot_receive', 507, 'Files cannot be received right now. Try again later.'],
  ])('says why a file was not taken: %s', async (code, status, text) => {
    // Arrange
    const { server, visit } = await world();
    const uploads = await visit();
    server.intercept = (route) =>
      route.startsWith('PUT /staged') || route === 'POST /uploads'
        ? problem(status, code)
        : undefined;

    // Act
    await uploads.sendFiles([small('a.txt'), patternFile(LARGE, 'b.bin')]);
    await settle(uploads);

    // Assert
    expect(uploads.jobs.map((job) => job.errorText)).toEqual([text, text]);
  });

  it('asks for the password again when its time ran out, and goes on once it was entered', async () => {
    // Arrange
    const { server, onlocked, visit } = await world();
    const uploads = await visit();
    server.intercept = (route) =>
      route.startsWith('PUT /staged') ? problem(401, 'password_required') : undefined;
    await uploads.sendFiles([small('a.txt'), small('b.txt')]);
    await vi.waitFor(() => expect(onlocked).toHaveBeenCalledTimes(2));
    server.intercept = () => undefined;

    // Act
    uploads.unlocked();
    await settle(uploads);

    // Assert
    expect(server.received).toEqual(['a.txt', 'b.txt']);
  });
});
