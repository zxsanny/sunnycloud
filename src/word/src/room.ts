// The document as everybody in its room holds it: every edit of a person comes through here before the others get it.

import type { YrsSession } from '@betteroffice/docx/yrs';
import { decodeStateVector, parseUpdateMeta } from 'yjs';

import { follow, open, save } from './word.ts';

export class Room {
  private constructor(
    private readonly original: Uint8Array,
    private readonly session: YrsSession,
  ) {}

  static async open(original: Uint8Array): Promise<Room> {
    return Room.follow(original, await open(original), []);
  }

  /** A room that was there before: the state it had, and every edit since. */
  static async follow(original: Uint8Array, state: Uint8Array, edits: Uint8Array[]): Promise<Room> {
    const session = await follow(original);
    session.loadState(state);
    const room = new Room(original, session);
    edits.forEach((edit) => room.edit(edit));
    return room;
  }

  /** Throws when the update is no edit of this document. The room must not be used after that. */
  edit(update: Uint8Array): void {
    const { from, to } = parseUpdateMeta(update);
    const before = this.seen();
    for (const [author, first] of from) {
      if (first > (before.get(author) ?? 0)) throw new Error('an edit before it is missing');
    }
    this.session.applyUpdate(update);
    // The library keeps what it cannot place for later, and says nothing.
    const after = this.seen();
    for (const [author, end] of to) {
      if ((after.get(author) ?? 0) < end)
        throw new Error('it is built on something that is not there');
    }
  }

  state(): Uint8Array {
    return this.session.encodeState();
  }

  save(): Promise<Uint8Array> {
    return save(this.original, this.state());
  }

  private seen(): Map<number, number> {
    return decodeStateVector(this.session.encodeStateVector());
  }
}
