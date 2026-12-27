import { describe, expect, it, vi } from 'vitest';
import { patternBytes } from '../../../tests/support/files';
import { json } from '../../../tests/support/http';
import { inProcessWorker, pageApi } from '../../../tests/support/inProcessWorker';
import { UploadServer } from '../../../tests/support/uploadServer';
import { TransferService, type WorkerLike } from '.';

const target = {
  shareId: null,
  parentId: '0190aaaa-0000-7000-8000-00000000f001',
  name: 'notes.txt',
  baseRevision: '0190aaaa-0000-7000-8000-00000000f002',
};
const BATCH = 'POST /api/v1/commits:batch';
const NODE = '0190aaaa-0000-7000-8000-00000000f003';
const REVISION = '0190aaaa-0000-7000-8000-00000000f004';

interface Batch {
  commit_id: string;
  entries: { base_revision?: string; name: string }[];
}

function setup() {
  const server = new UploadServer();
  const worker = inProcessWorker(server);
  const service = new TransferService({
    api: pageApi(server),
    connect: worker.connect,
    batchRetryMs: 0,
  });
  const batches: Batch[] = [];
  /** Answers every batch with `entry`, after failing the first `lost` of them like a cut connection. */
  const answer = (entry: object, lost = 0) =>
    server.faults.push((request, route) => {
      if (route !== BATCH) return undefined;
      return (request.json() as Promise<Batch>).then((body) => {
        batches.push(body);
        if (batches.length <= lost) throw new TypeError('connection lost');
        return json({ entries: [entry] });
      });
    });
  return { server, service, answer, batches };
}

const committed = { status: 'committed', node_id: NODE, revision_id: REVISION };
const text = () => new Blob(['edited text\n']);

describe('saving an edited file', () => {
  it('stages the text and commits it on the revision the edit commits from, with no transfer row', async () => {
    // Arrange
    const { server, service, answer, batches } = setup();
    answer(committed);

    // Act
    const result = await service.saveFile(text(), target);

    // Assert
    expect(result).toEqual({
      ok: true,
      value: { nodeId: NODE, revisionId: REVISION, conflictCopy: false },
    });
    expect(batches[0]?.entries).toEqual([
      expect.objectContaining({ name: 'notes.txt', base_revision: target.baseRevision }),
    ]);
    expect(server.requests.filter((r) => r === 'PUT /api/v1/staged-uploads/:id')).toHaveLength(1);
    expect(service.jobs).toEqual([]);
  });

  it('reports the conflict copy the server made of a file that had changed', async () => {
    // Arrange
    const { service, answer } = setup();
    answer({ ...committed, conflict_copy: '0190aaaa-0000-7000-8000-00000000f005' });

    // Act
    const result = await service.saveFile(text(), target);

    // Assert
    expect(result).toEqual({
      ok: true,
      value: { nodeId: NODE, revisionId: REVISION, conflictCopy: true },
    });
  });

  it('sends a commit whose answer was lost again with the same commit ID', async () => {
    // Arrange
    const { service, answer, batches } = setup();
    answer(committed, 1);

    // Act
    const result = await service.saveFile(text(), target);

    // Assert
    expect(result.ok).toBe(true);
    expect(batches).toHaveLength(2);
    expect(batches[1]?.commit_id).toBe(batches[0]?.commit_id);
  });

  it('commits nothing once the changes are discarded', async () => {
    // Arrange
    const { server, service, answer, batches } = setup();
    answer(committed);
    const discard = new AbortController();
    server.faults.push((_, route) => {
      if (route === 'PUT /api/v1/staged-uploads/:id') discard.abort();
      return undefined;
    });

    // Act
    const result = await service.saveFile(text(), { ...target, signal: discard.signal });

    // Assert
    expect(result.ok).toBe(false);
    expect(batches).toEqual([]);
  });

  it('says why the server refused the file', async () => {
    // Arrange
    const { service, answer } = setup();
    answer({ status: 'entry_error', code: 'quota_exceeded' });

    // Act
    const result = await service.saveFile(text(), target);

    // Assert
    expect(result).toEqual({
      ok: false,
      error: { code: 'QuotaExceeded', text: 'Storage quota reached.' },
    });
  });

  it('answers every save when the Worker cannot start, also the next one', async () => {
    // Arrange
    const server = new UploadServer();
    const broken: WorkerLike = {
      onmessage: null,
      onerror: null,
      terminate() {},
      postMessage() {},
    };
    const connect = () => {
      queueMicrotask(() => broken.onerror?.(new Event('error')));
      return broken;
    };
    const service = new TransferService({ api: pageApi(server), connect });
    vi.spyOn(console, 'error').mockImplementation(() => {});

    // Act
    const first = await service.saveFile(text(), target);
    const second = await service.saveFile(text(), target);

    // Assert
    expect([first.ok, second.ok]).toEqual([false, false]);
  });

  it('sends a file above 2 MiB in blocks, on the same revision and with its client meta', async () => {
    // Arrange
    const { server, service } = setup();
    const commits: { base_revision?: string; client_meta?: unknown }[] = [];
    server.faults.push((request, route) => {
      if (route !== 'POST /api/v1/commits') return undefined;
      void request
        .clone()
        .json()
        .then((body) => commits.push(body));
      return undefined;
    });
    const content = new Blob([patternBytes(3 * 1024 * 1024)]);

    // Act
    const result = await service.saveFile(content, { ...target, clientMeta: { key: 'wrapped' } });

    // Assert
    expect(result).toMatchObject({ ok: true, value: { conflictCopy: false } });
    expect(commits).toEqual([
      expect.objectContaining({
        base_revision: target.baseRevision,
        client_meta: { key: 'wrapped' },
      }),
    ]);
    expect(service.jobs).toEqual([]);
  });
});
