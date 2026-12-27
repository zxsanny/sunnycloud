import type { LiveOptions } from '$lib/live';

/** A file of an open vault in an editor: the page alone can read it, and has the only copy of what is not saved. */
export interface SealedFile {
  /** The name as the person knows it; the server's list has it encrypted. */
  label: string;
  /** The room on this page. */
  socket: NonNullable<LiveOptions['socket']>;
  /** There are edits that are not stored. The room knows it also while the editor has no connection to it. */
  readonly unsaved: boolean;
  save: () => void;
  /** Saves the file to the computer. False: it could not be written with the last edits, so it is without them. */
  download: () => Promise<boolean>;
}
