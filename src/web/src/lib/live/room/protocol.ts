/** What a room asks of its Worker. Every question is about the one file the Worker was started for. */
export interface Calls {
  /** A workbook as `State` has it: the file and the edits since. */
  openSheet: { args: { state: Uint8Array }; result: null };
  /** The entry for the log; refused with the word of `Refused` (`live_edit.md`). */
  editSheet: { args: { edit: Uint8Array }; result: Uint8Array };
  saveSheet: { args: object; result: Uint8Array };
  /** The state that a Word document starts with. */
  openWord: { args: { file: Uint8Array }; result: Uint8Array };
  saveWord: { args: { file: Uint8Array; state: Uint8Array }; result: Uint8Array };
}

export type CallName = keyof Calls;

export type ToWorker = {
  [Name in CallName]: { id: number; call: Name; args: Calls[Name]['args'] };
}[CallName];

export type FromWorker =
  | { id: number; value: Uint8Array | null }
  /** `broken`: the engine itself gave up, and this Worker answers nothing sensible any more. */
  | { id: number; refused: string; broken: boolean };
