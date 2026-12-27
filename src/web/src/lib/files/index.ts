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
  versionContentUrl,
} from './preview';
export { isOffline, noticeIfOffline, OFFLINE_TEXT } from './offline';
export type { LightboxSource, PreviewKind, ThumbState } from './preview';
export { viewPreference } from './prefs.svelte';
export type { ViewMode } from './prefs.svelte';
export { renderMode } from './renderMode';
export { VersionHistory, foldVersions } from './versions.svelte';
export { isZip } from './zipFile';
export { encodeText, editorOf, opensInEditor } from './textFile';
export type { TextDocument } from './textFile';
