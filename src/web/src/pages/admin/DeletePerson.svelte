<script lang="ts">
  import { api, type ApiError } from '$lib/api';
  import { Button, Field, Modal } from '$lib/ui';
  import SectionError from '../account/SectionError.svelte';
  import type { AdminUser } from './UserList.svelte';
  import { userName } from './view';

  interface Props {
    user: AdminUser;
    onclose: () => void;
    ondeleted: () => void;
  }

  let { user, onclose, ondeleted }: Props = $props();

  let typed = $state('');
  let deleting = $state(false);
  let refusal = $state<ApiError | null>(null);

  const name = $derived(userName(user).trim());

  /** The answer decides what the page shows, so the dialog waits for it. */
  function close() {
    if (!deleting) onclose();
  }

  async function remove() {
    deleting = true;
    refusal = null;
    const result = await api.deleteAdminUser(user.id);
    deleting = false;
    if (result.ok) ondeleted();
    else refusal = result.error;
  }
</script>

<Modal title="Delete {name}?" width={560} onclose={close}>
  <div class="flex flex-col gap-4">
    <p class="text-row">
      <strong class="font-bold">This cannot be undone.</strong> All files, shares and links of
      {name} are erased, and they are signed out everywhere within seconds. Older server backups can still
      contain them. To only keep them out, use Deactivate: their files stay.
    </p>
    <Field
      label="Type {name} to confirm"
      bind:value={typed}
      autocomplete="off"
      spellcheck={false}
    />
    {#if refusal}
      <SectionError what="{name} was not deleted." error={refusal} />
    {/if}
  </div>
  {#snippet footer()}
    <Button variant="ghost" disabled={deleting} onclick={close}>Cancel</Button>
    <Button
      variant="danger"
      loading={deleting}
      disabled={typed.trim() !== name}
      disabledReason="Type the name to confirm."
      onclick={remove}>Delete person</Button
    >
  {/snippet}
</Modal>
