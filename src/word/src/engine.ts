// The questions of the server about one Word file (contract `office_process.md`).

import { MOST_BYTES, split, type Message } from './frames.ts';
import { Room } from './room.ts';
import { Refused, Unreadable } from './word.ts';

export const ASK = {
  /** The file. Answered with nothing. */
  OPEN: 1,
  /** Answered with the file as it is now. */
  SAVE: 2,
  /** Answered with the shared state as it is now. The first time it tries whether an edit of this file can be saved. */
  STATE: 16,
  /** A state and the edits since, each behind its length. Asked in place of the first `STATE`. Answered with nothing. */
  FOLLOW: 17,
  /** An edit of a person. Answered with nothing. */
  EDIT: 18,
};

export const ANSWER = { DONE: 0, REFUSED: 1, UNREADABLE: 2 };

const NOTHING = new Uint8Array();

export class Engine {
  private original: Uint8Array | null = null;
  private room: Room | null = null;

  /** Throws after an edit that is none: the document may be damaged, and the process has to end. */
  async answer({ kind, bytes }: Message): Promise<Message> {
    if (kind === ASK.EDIT && this.room) {
      this.room.edit(bytes);
      return { kind: ANSWER.DONE, bytes: NOTHING };
    }
    try {
      const answer = await this.ask(kind, bytes);
      if (answer.length > MOST_BYTES) throw new Refused('above the largest answer');
      return { kind: ANSWER.DONE, bytes: answer };
    } catch (error) {
      const why = error instanceof Error ? error.message : String(error);
      // What was not foreseen is no edit either: the file on the disk is as it was.
      return {
        kind: error instanceof Unreadable ? ANSWER.UNREADABLE : ANSWER.REFUSED,
        bytes: Buffer.from(why),
      };
    }
  }

  private async ask(question: number, bytes: Uint8Array): Promise<Uint8Array> {
    const { original, room } = this;
    if (question === ASK.OPEN && !original) {
      this.original = bytes;
      return NOTHING;
    }
    if (question === ASK.STATE && original) {
      this.room ??= await Room.open(original);
      return this.room.state();
    }
    if (question === ASK.FOLLOW && original && !room) {
      const [state, ...edits] = split(bytes);
      if (!state) throw new Refused('no state to go on from');
      this.room = await Room.follow(original, state, edits);
      return NOTHING;
    }
    if (question === ASK.SAVE && room) return room.save();
    throw new Refused('no such question now');
  }
}
