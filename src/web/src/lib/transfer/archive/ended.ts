import type { ArchiveFailure } from '../protocol';

/** Why reading or making a zip came to its end; `path` is the file it is about. */
export class ArchiveEnded extends Error {
  constructor(
    readonly reason: ArchiveFailure,
    readonly path?: string,
  ) {
    super(reason);
  }
}
