import { editorOf } from '$lib/files';

/** Whether a file of the vault opens in an editor, by its opened name. Any other can only be downloaded. */
export function opensHere(label: string | null): boolean {
  const editor = label === null ? null : editorOf({ name: label, media_type: null });
  return editor === 'sheet' || editor === 'word';
}
