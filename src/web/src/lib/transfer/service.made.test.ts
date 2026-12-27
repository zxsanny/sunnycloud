import { describe, expect, it, vi } from 'vitest';
import { patternFile } from '../../../tests/support/files';
import { problem } from '../../../tests/support/http';
import { PARENT, SIZE, installResumeHooks, settle, world } from './service.resume.test-support';

installResumeHooks();

const BASE = '0190aaaa-0000-7000-8000-00000000f002';
const STAGE = 'PUT /api/v1/staged-uploads/:id';
const text = (name: string) => new File(['some text'], name);

describe('uploading files that the browser made (AZ-4933, AZ-4934)', () => {
  it.each([
    ['small', () => text('a.zip')],
    ['large', () => patternFile(SIZE, 'a.zip')],
  ])('saves a %s zip as a version of the one it was made from', async (_, make) => {
    // Arrange
    const w = world();
    const bodies: string[] = [];
    w.server.faults.push((request, route) => {
      if (/commits|\/uploads$/.test(route))
        void request
          .clone()
          .text()
          .then((b) => bodies.push(b));
      return undefined;
    });
    const service = w.tab();
    const released = vi.fn();

    // Act
    await service.enqueueUpload([make()], PARENT, [], null, { baseRevision: BASE, released });
    await settle(service);

    // Assert
    expect(service.jobs[0]?.state).toBe('done');
    expect(bodies.length).toBeGreaterThan(0);
    expect(bodies.every((body) => body.includes(`"base_revision":"${BASE}"`))).toBe(true);
    expect(released).toHaveBeenCalledTimes(1);
  });

  it('leaves no resume record: nobody could select the file again', async () => {
    // Arrange
    const w = world();
    const put = vi.spyOn(w.records, 'put');
    const service = w.tab();

    // Act
    await service.enqueueUpload([patternFile(SIZE, 'big.bin')], PARENT, [], null, {
      released: vi.fn(),
    });
    await settle(service);

    // Assert
    expect(service.jobs[0]?.state).toBe('done');
    expect(put).not.toHaveBeenCalled();
  });

  it.each(['retry', 'dismiss'] as const)(
    'keeps the files while one that failed can be tried again: %s',
    async (then) => {
      // Arrange
      const w = world();
      let refusing = true;
      w.server.faults.push((_, route) =>
        refusing && route === STAGE ? problem(400, 'invalid_name') : undefined,
      );
      const service = w.tab();
      const released = vi.fn();

      // Act
      await service.enqueueUpload([text('a.txt'), text('b.txt')], PARENT, [], null, { released });
      await vi.waitFor(() =>
        expect(service.jobs.filter(({ state }) => state === 'failed')).toHaveLength(3),
      );
      const failed = service.jobs.filter(({ files }) => files === undefined).map(({ id }) => id);
      const before = released.mock.calls.length;
      refusing = false;
      for (const id of failed) {
        if (then === 'retry') service.retryUpload(id);
        else service.dismiss(id);
      }

      // Assert
      expect(before).toBe(0);
      await vi.waitFor(() => expect(released).toHaveBeenCalledTimes(1));
      if (then === 'retry') expect(w.server.nodes).toHaveLength(2);
    },
  );
});
