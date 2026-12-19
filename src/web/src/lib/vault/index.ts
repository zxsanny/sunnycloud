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

/** The one vault of the page. Its Worker starts with the first call and ends with the lock. */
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
  record: (accountId, sharedVault) => new KnownRecord(accountId, localStorage, sharedVault),
  upload: (file) => transfer.uploadSealed(file),
  cancelUpload: (id) => transfer.cancelUpload(id),
  uploaded: (id) => transfer.jobs.find((job) => job.id === id)?.bytesDone ?? 0,
  download: browserDownloadEnv(),
});
