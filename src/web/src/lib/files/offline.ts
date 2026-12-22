import { api } from '$lib/api';
import { notices } from '$lib/notices';

/** For a file that lies only on lent computers of which none is on now (AZ-4749). */
export const OFFLINE_TEXT =
  'It lies on family computers that are off or not connected right now. It is safe: try again when they are on.';

/** Whether the server cannot give the file now because the computers that hold it are off. */
export async function isOffline(nodeId: string, shareId: string | null): Promise<boolean> {
  const answer = await api.getContentRange({ kind: 'node', id: nodeId, shareId }, 0, 0);
  if (!answer.ok) return answer.error.reason === 'holders_offline';
  await answer.value.body?.cancel();
  return false;
}

/** Beside a download the browser runs itself, whose failure it shows without a reason. */
export async function noticeIfOffline(nodeId: string, shareId: string | null, name: string) {
  if (await isOffline(nodeId, shareId)) {
    notices.show({
      key: `offline:${nodeId}`,
      variant: 'info',
      title: `"${name}" cannot be opened now`,
      text: OFFLINE_TEXT,
      dismissible: true,
    });
  }
}
