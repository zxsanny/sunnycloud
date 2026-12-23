<script lang="ts">
  import type { GoogleDriveConnection } from '$lib/api';
  import { Banner, Button, Modal } from '$lib/ui';
  import type { Action } from './view';

  interface Props {
    connection: GoogleDriveConnection;
    actions: Action[];
    /** The action under way: its button shows a spinner, the others wait. */
    busy: Action | null;
    onconnect: () => void;
    ondisconnect: () => void;
  }

  let { connection, actions, busy, onconnect, ondisconnect }: Props = $props();

  /** Disconnecting asks first: the access at Google is revoked and the copy stops. */
  let asking = $state(false);

  function confirm() {
    asking = false;
    ondisconnect();
  }
</script>

<section
  class="flex flex-col gap-3 rounded-card border border-line bg-raised p-5"
  aria-labelledby="drive-connection-h"
>
  <h2 id="drive-connection-h" class="text-h3">Google Drive</h2>
  {#if connection.state === 'not_connected'}
    <p class="text-small text-ink-2">
      Connect your Google account once. sunnycloud gets read-only access: it copies your Drive into
      your files and never changes anything in Google Drive.
    </p>
  {:else if connection.state === 'reconnect_needed'}
    <Banner variant="warning">
      <strong class="font-bold">Google no longer accepts the connection.</strong>
      Reconnect to go on copying{connection.google_email ? ` from ${connection.google_email}` : ''}.
    </Banner>
  {:else}
    <p class="text-body" data-testid="drive-connected">
      Connected as <strong class="font-bold"
        >{connection.google_email ?? 'your Google account'}</strong
      >
    </p>
  {/if}
  <div class="flex flex-wrap gap-2">
    {#if actions.includes('connect')}
      <Button variant="primary" loading={busy === 'connect'} onclick={onconnect}>
        Connect Google Drive
      </Button>
    {/if}
    {#if actions.includes('reconnect')}
      <Button variant="primary" loading={busy === 'reconnect'} onclick={onconnect}>
        Reconnect
      </Button>
    {/if}
    {#if actions.includes('disconnect')}
      <Button
        variant="danger-ghost"
        loading={busy === 'disconnect'}
        disabled={busy !== null && busy !== 'disconnect'}
        disabledReason="Another change is on its way."
        onclick={() => (asking = true)}
      >
        Disconnect…
      </Button>
    {/if}
  </div>
</section>

{#if asking}
  <Modal title="Disconnect Google Drive?" width={560} onclose={() => (asking = false)}>
    <p class="text-body">
      sunnycloud stops copying and asks Google to remove its access. The files copied so far stay in
      your files.
    </p>
    {#snippet footer()}
      <Button onclick={() => (asking = false)}>Cancel</Button>
      <Button variant="danger" onclick={confirm}>Disconnect</Button>
    {/snippet}
  </Modal>
{/if}
