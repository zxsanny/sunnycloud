import { api } from '$lib/api';
import { notices } from '$lib/notices';
import { session } from '$lib/session';
import { browserDownloadEnv, browserScratch, removeOldPrivateFiles } from './browserEnv';
import { LinkTransfer, recordOwnerOf, type LinkDeps } from './linkTransfer.svelte';
import { ResumeStore } from './resume';
import type { WorkerLike } from './jobs';
import { TransferService } from './service.svelte';

export { UPLOAD_ERROR_TEXT, tooManyFilesText } from './errors';
export type { UploadError } from './errors';
export { MAX_INFLIGHT_FILES, MAX_SELECTION_FILES } from './jobs';
export type {
  EnqueueResult,
  JobProgress,
  ResumeOutcome,
  ResumeResult,
  SealedUpload,
  SealedUploadEnd,
  SealedUploadStarted,
  UploadSelection,
  UploadSource,
  WorkerLike,
} from './jobs';
export { DOWNLOAD_FAILURE_TEXT, LEFT_OUT_TEXT, VERIFIED_TEXT, unverifiedText } from './errors';
export { HASH_VERIFY_MAX_FF_SAFARI } from './downloadPlan';
export type { DownloadEnv, DownloadOutcome, DownloadTarget } from './downloadPlan';
export { matchesRecord } from './resume';
export type { ResumeRecord } from './resume';
export { LinkTransfer } from './linkTransfer.svelte';
export { TransferService } from './service.svelte';
export type { ArchiveResult, Unpacked } from './archives';
export { archiveFailureText } from './errors';
export type { ArchiveFailure, RemoteZip, ZipEntry } from './protocol';
export { zipItemOf } from './zipSource';
export type { SaveResult, SaveTarget } from './saves';
export { browserDownloadEnv } from './browserEnv';
export { FolderNames, fitsZip, safeName, savedName } from './zipNames';

const connect = () =>
  new Worker(new URL('./transfer.worker.ts', import.meta.url), {
    type: 'module',
  }) as unknown as WorkerLike;

const resume = new ResumeStore(() =>
  notices.show({
    key: 'resume-unavailable',
    variant: 'info',
    title: 'Interrupted uploads cannot be resumed in this browser.',
    text: 'Storage is blocked here. Uploads still work, but one that is interrupted has to start again.',
    dismissible: true,
  }),
);

/** The page-facing transfer service. Its Worker starts with the first upload. */
export const transfer = new TransferService({
  api,
  connect,
  resume,
  accountId: () => session.account?.id ?? null,
  download: browserDownloadEnv(),
  scratch: browserScratch(),
});

/** The uploads of a visitor through a link, with those of an earlier visit listed as stopped. */
export async function openLinkTransfer(
  token: string,
  on: Pick<LinkDeps, 'onended' | 'onlocked'>,
): Promise<LinkTransfer> {
  const recordOwner = await recordOwnerOf(token);
  const uploads = new LinkTransfer({ api, connect, resume, token, recordOwner, ...on });
  await uploads.loadStopped();
  return uploads;
}

// A page that is closed, frozen or sent to the back-forward cache takes its Worker with it: the uploads stop and
// keep their resume records.
if (typeof window !== 'undefined') {
  window.addEventListener('pagehide', () => transfer.suspend());
  void removeOldPrivateFiles();
}
