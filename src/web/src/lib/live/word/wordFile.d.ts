/** The state a document starts with. Refuses one whose edits could not be saved. */
export function open(original: Uint8Array): Promise<Uint8Array>;
/** `src/word/src/word.ts` as the page uses it (`$word-file`): checked with its own project, bundled with this one. */
export function save(original: Uint8Array, state: Uint8Array): Promise<Uint8Array>;
