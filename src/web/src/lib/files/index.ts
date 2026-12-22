export { folderStore, removalMemorySizeForTests } from './folder.svelte';
export { compareCodePoints, nameKey } from './names';
export type { EndedBy, FolderStatus } from './folder.svelte';
export {
  contentUrl,
  folderHref,
  sharedVaultHref,
  vaultFolderHref,
  vaultHref,
  lightboxSource,
  previewKind,
  revisionContentUrl,
  thumbnailUrl,
} from './preview';
export { isOffline, noticeIfOffline, OFFLINE_TEXT } from './offline';
export type { LightboxSource, PreviewKind, ThumbState } from './preview';
export { viewPreference } from './prefs.svelte';
export type { ViewMode } from './prefs.svelte';
export { renderMode } from './renderMode';
export { decodeText, encodeText, MAX_EDIT_BYTES, opensInEditor, openText } from './textFile';
export type { OpenedText, TextDocument } from './textFile';
