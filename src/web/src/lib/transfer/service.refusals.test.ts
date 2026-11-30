import { describe, expect, it, vi } from 'vitest';
import { problem } from '../../../tests/support/http';
import { inProcessWorker, pageApi } from '../../../tests/support/inProcessWorker';
import { UploadServer, type ServerOptions } from '../../../tests/support/uploadServer';
import { MAX_INFLIGHT_FILES, TransferService, type JobProgress } from '.';

// Refusals inside a selection of several files (batch 150 review F1, F3, F6).

const PARENT = '0190aaaa-0000-7000-8000-00000000f001';
const STAGE = 'PUT /api/v1/staged-uploads/:id';
const BATCH = 'POST /api/v1/commits:batch';

function setup(options: ServerOptions = {}) {
  const server = new UploadServer(options);
  const worker = inProcessWorker(server);
  const service = new TransferService({
    api: pageApi(server),
    connect: worker.connect,
    batchRetryMs: 0,
  });
  return { server, service };
}

const tiny = (count: number, prefix = 'file') =>
  Array.from(
    { length: count },
    (_, i) => new File([new Uint8Array((i % 9) + 1)], `${prefix}-${i}.bin`),
  );

const ended = (jobs: JobProgress[]) =>
  jobs.every((j) => j.state === 'done' || j.state === 'failed' || j.state === 'cancelled');

async function settle(service: TransferService) {
  await vi.waitFor(() => expect(ended(service.jobs)).toBe(true), { timeout: 20_000 });
}

const count = (server: UploadServer, route: string) =>
  server.requests.filter((r) => r === route).length;

describe('StagedCapReached while a batch is in flight (F1)', () => {
  it('stages and commits the rest when that batch then fails for good', async () => {
    // Arrange: 20 files stage and go out as one batch; every later staging request waits for that batch to be
    // sent and is then refused as a full staging area, so the hold starts with nothing else staged. The batch then
    // fails with a 422, after which staging works again.
    const { server, service } = setup({ batchMaxEntries: 20 });
    let stagings = 0;
    let refused = 0;
    let refusing = true;
    let firstBatch = true;
    let batchArrived: () => void = () => {};
    const arrived = new Promise<void>((resolve) => (batchArrived = resolve));
    let answer: () => void = () => {};
    const answered = new Promise<void>((resolve) => (answer = resolve));
    server.faults.push((_request, route) => {
      if (route === STAGE) {
        stagings += 1;
        if (stagings <= 20 || !refusing) return undefined;
        return arrived.then(() => {
          refused += 1;
          return problem(409, 'staged_cap_reached');
        });
      }
      if (route === BATCH && firstBatch) {
        firstBatch = false;
        batchArrived();
        return answered.then(() => {
          refusing = false;
          return problem(422, 'invalid_request');
        });
      }
      return undefined;
    });

    // Act
    await service.enqueueUpload(tiny(40), PARENT);
    await vi.waitFor(() => expect(refused).toBeGreaterThan(0));
    answer();
    await settle(service);

    // Assert
    expect(server.nodes).toHaveLength(20);
    expect(service.jobs[0]).toMatchObject({ state: 'failed', files: { done: 20, total: 40 } });
    expect(service.jobs.filter((j) => j.error === 'Failed')).toHaveLength(20);
  });
});

describe('a refusal about the account (F3)', () => {
  it('ends a 1,000-file selection at the first 507 with one row, few requests and no row per file', async () => {
    // Arrange
    const { server, service } = setup({ batchMaxEntries: 100 });
    server.faults.push((_request, route) =>
      route === BATCH ? problem(507, 'quota_exceeded') : undefined,
    );

    // Act
    await service.enqueueUpload(tiny(1000), PARENT);
    await settle(service);

    // Assert
    expect(service.jobs).toHaveLength(1);
    expect(service.jobs[0]).toMatchObject({
      state: 'failed',
      error: 'QuotaExceeded',
      errorText: 'Storage quota reached.',
      files: { done: 0, total: 1000 },
    });
    // The first batch and its two retries (a 507 is transient), and no other batch.
    expect(count(server, BATCH)).toBe(3);
    expect(count(server, STAGE)).toBeLessThanOrEqual(MAX_INFLIGHT_FILES);
    expect(server.nodes).toEqual([]);
  });

  it('keeps a refusal about one file on that file’s row and goes on with the rest', async () => {
    // Arrange
    const { server, service } = setup();
    const files = [...tiny(3), new File([new Uint8Array(4)], '<bad>.bin')];

    // Act
    await service.enqueueUpload(files, PARENT);
    await settle(service);

    // Assert
    expect(server.nodes).toHaveLength(3);
    expect(service.jobs.map((j) => [j.name, j.state, j.error])).toEqual([
      ['4 files', 'failed', undefined],
      ['<bad>.bin', 'failed', 'InvalidName'],
    ]);
  });
});

describe('a selection whose files were all refused (F6)', () => {
  it('ends failed with the count of files not uploaded, not done', async () => {
    // Arrange
    const { server, service } = setup();
    const files = [1, 2, 3].map((i) => new File([new Uint8Array(i)], `<bad>-${i}.bin`));

    // Act
    await service.enqueueUpload(files, PARENT);
    await settle(service);

    // Assert
    expect(server.nodes).toEqual([]);
    expect(service.jobs[0]).toMatchObject({
      state: 'failed',
      errorText: '3 files were not uploaded; each is listed with its reason.',
      files: { done: 0, total: 3 },
    });
    expect(service.jobs.slice(1).map((j) => j.error)).toEqual([
      'InvalidName',
      'InvalidName',
      'InvalidName',
    ]);
  });
});
