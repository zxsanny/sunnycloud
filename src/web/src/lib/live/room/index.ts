import { SheetContents, WordContents } from './contents';
import { RoomEngine } from './engine';
import { Room, type RoomOptions } from './room';

export type { Room, Stored } from './room';

/** As the server's rooms (`live_edit.md`, "Limits"). */
export const MOST_OFFICE_BYTES = 10 * 1024 * 1024;

export interface OpenRoom extends Omit<RoomOptions, 'contents' | 'times'> {
  kind: 'sheet' | 'word';
}

/** A room on this page. `end` it: its engine is a Worker. */
export function openRoom({ kind, ...options }: OpenRoom): Room {
  const Contents = kind === 'sheet' ? SheetContents : WordContents;
  return new Room({ ...options, contents: new Contents(options.original, new RoomEngine()) });
}
