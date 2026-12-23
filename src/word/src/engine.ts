// One Word file and the questions about it. It keeps the original and no edits: those are with the server, which sends
// all of them with every save.

import { MOST_BYTES, type Message } from './frames.ts';
import { open, Refused, save, Unreadable } from './word.ts';

export const ASK = {
  /** The file. Answered with nothing. */
  OPEN: 1,
  /** Answered with the shared state of the file before the first edit. */
  STATE: 16,
  /** A shared state of the file. Answered with the file as this state has it. */
  WRITE: 17,
};

export const ANSWER = { DONE: 0, REFUSED: 1, UNREADABLE: 2 };

export class Engine {
  private original: Uint8Array | null = null;

  async answer({ kind, bytes }: Message): Promise<Message> {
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
    if (question === ASK.OPEN && !this.original) {
      this.original = bytes;
      return new Uint8Array();
    }
    if (question === ASK.STATE && this.original) return open(this.original);
    if (question === ASK.WRITE && this.original) return save(this.original, bytes);
    throw new Refused('no such question now');
  }
}
