/** Files that several people edit at once. Loaded when the first one is opened: the page does not carry it. */
export { TextView } from './editor';
export { LiveFile } from './liveFile.svelte';
export type { LiveConnection, LiveEnd, LiveOptions, LivePerson } from './connection.svelte';
export type { SaveTrouble } from './frames';
export type { TakenBack } from './liveFile.svelte';
// `$lib/live/word` is loaded apart from the text editor; only its types are here.
export type { LiveWord, WordView } from './word';
