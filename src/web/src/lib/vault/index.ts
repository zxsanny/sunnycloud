import { api } from '$lib/api';
import { session } from '$lib/session';
import { browserDownloadEnv, transfer } from '$lib/transfer';
import { VaultClient, type VaultWorkerLike } from './client';
import { KnownRecord } from './known';
import { VaultStore } from './vault.svelte';

export { isTaken } from './names';
export type { VaultEntry } from './names';
export { failureText, limitText } from './texts';
export type { VaultJob } from './vault.svelte';
export type { OpenFile } from './editing';
export type { ZipRun } from './zipDownload.svelte';

export { VaultList } from './list.svelte';

/** The vault the page shows; opening another one locks it. Its Worker starts with the first call and ends with the lock. */
export const vault = new VaultStore({
  api,
  client: new VaultClient(
    () =>
      new Worker(new URL('./vault.worker.ts', import.meta.url), {
        type: 'module',
      }) as unknown as VaultWorkerLike,
  ),
  accountId: async () => {
    if (session.account === null) await session.load();
    return session.account?.id ?? null;
  },
  record: (accountId, vaultId, shared) => new KnownRecord(accountId, localStorage, vaultId, shared),
  upload: (file) => transfer.uploadSealed(file),
  save: (content, target) => transfer.saveFile(content, target),
  cancelUpload: (id) => transfer.cancelUpload(id),
  uploaded: (id) => transfer.jobs.find((job) => job.id === id)?.bytesDone ?? 0,
  download: browserDownloadEnv(),
});
