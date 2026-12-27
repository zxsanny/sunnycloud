<script lang="ts">
  import { onDestroy } from 'svelte';
  import type { NodeView } from '$lib/api';
  import { folderStore, isZip } from '$lib/files';
  import { nameKey } from '$lib/files/names';
  import { archiveFailureText, transfer, zipItemOf, type ArchiveFailure } from '$lib/transfer';
  import { Banner, Button, Field, Modal, ProgressBar } from '$lib/ui';
  import { MIN_PASSWORD, newZipName, passwordProblem } from './pack';
  import { remoteZip } from './remoteZip';

  /** Puts files and folders into a new zip, or into one that is in the folder (AZ-4934). */
  let {
    nodes,
    adding = false,
    onclose,
  }: { nodes: NodeView[]; adding?: boolean; onclose: () => void } = $props();

  const id = $props.id();
  const { folder, shareId } = folderStore;
  // By id: the list gives another object for the same item.
  const zips = folderStore.items.filter(
    (item) => isZip(item) && !nodes.some((node) => node.node_id === item.node_id),
  );

  // svelte-ignore state_referenced_locally
  let name = $state(newZipName(nodes, folderStore.items));
  let nameError = $state<string>();
  let zipId = $state(zips[0]?.node_id ?? '');
  let protect = $state(false);
  let password = $state('');
  let repeated = $state('');
  let passwordError = $state<string>();
  let repeatError = $state<string>();
  /** The zip that gets the files is protected: its password is asked. */
  let locked = $state(false);
  let failure = $state<string | null>(null);
  let part = $state<number | null>(null);
  let work = new AbortController();
  onDestroy(() => work.abort());

  const what = $derived(nodes.length === 1 ? `“${nodes[0]?.name}”` : `${nodes.length} items`);

  function refuse(reason: ArchiveFailure, path?: string) {
    if (reason === 'Cancelled') return;
    if (reason === 'WrongPassword' || reason === 'NeedsPassword') {
      locked = true;
      passwordError = archiveFailureText(reason);
    } else failure = archiveFailureText(reason, path);
  }

  /** The name of a new zip, or null when something in the form is wrong. */
  function checked(): string | null {
    const typed = name.trim();
    const wanted = isZip({ kind: 'file', name: typed }) ? typed : `${typed}.zip`;
    if (folderStore.items.some((item) => nameKey(item.name) === nameKey(wanted)))
      nameError = 'A file or folder with this name already exists here.';
    if (protect) {
      passwordError = passwordProblem(password);
      if (password !== repeated) repeatError = 'The two passwords are not the same.';
    }
    return nameError || passwordError || repeatError ? null : wanted;
  }

  async function make(event: SubmitEvent) {
    event.preventDefault();
    if (part !== null || folder === null) return;
    failure = null;
    nameError = passwordError = repeatError = undefined;
    // As it is listed now: it may have changed since the dialog opened.
    const into = adding ? folderStore.items.find((item) => item.node_id === zipId) : undefined;
    const wanted = adding ? into?.name : checked();
    if (wanted === undefined) failure = 'This zip is not in the folder any more.';
    if (adding && locked && password === '') refuse('NeedsPassword');
    if (!wanted || passwordError) return;
    work = new AbortController();
    part = 0;
    if (into && !locked) {
      const listed = await transfer.archives.list(remoteZip(into, shareId), work.signal);
      if (!listed.ok || listed.value.some((entry) => entry.encrypted)) {
        part = null;
        refuse(listed.ok ? 'NeedsPassword' : listed.reason);
        return;
      }
    }
    const made = await transfer.archives.pack(
      {
        items: nodes.map(zipItemOf),
        shareId,
        password: (adding ? locked : protect) ? password : null,
        into: into ? remoteZip(into, shareId) : null,
      },
      work.signal,
      (done) => (part = done),
    );
    if (!made.ok) {
      part = null;
      refuse(made.reason, made.path);
      return;
    }
    const { value, drop } = made.value;
    const queued = await transfer.enqueueUpload(
      [new File([value], wanted, { lastModified: Date.now() })],
      folder.node_id,
      [],
      shareId,
      {
        baseRevision: into?.current_revision ?? undefined,
        released: drop,
      },
    );
    if (queued.ok) {
      onclose();
      return;
    }
    drop();
    part = null;
    failure = queued.error.text;
  }

  /** While it packs only Cancel ends it: Escape would throw the work away. */
  function close() {
    if (part === null) onclose();
  }
</script>

{#snippet footer()}
  {#if part !== null}
    <Button variant="ghost" onclick={() => work.abort()}>Cancel</Button>
  {:else}
    <Button variant="ghost" onclick={onclose}>Cancel</Button>
    <Button
      type="submit"
      form="{id}-form"
      variant="primary"
      disabled={!adding && name.trim() === ''}
      disabledReason="Type a name first."
    >
      {adding ? 'Add' : 'Create zip'}
    </Button>
  {/if}
{/snippet}

<Modal title={adding ? 'Add to a zip' : 'New zip'} width={560} onclose={close} {footer}>
  {#if failure}
    <Banner variant="danger">{failure}</Banner>
  {/if}
  <form id="{id}-form" class="flex flex-col gap-4" onsubmit={make}>
    <p class="text-small text-ink-2">
      {#if adding}
        A copy of {what} goes into the zip. The zip as it is now stays in its version history.
      {:else}
        A copy of {what} goes into the zip; the originals stay.
      {/if}
    </p>
    {#if adding}
      <div class="flex flex-col gap-1.5">
        <label class="text-small font-[650] text-ink" for="{id}-zip">Zip in this folder</label>
        <select
          id="{id}-zip"
          class="h-10 w-full rounded-control border border-line-strong bg-raised px-3 text-ink"
          disabled={part !== null}
          bind:value={
            () => zipId,
            (chosen) => {
              zipId = chosen;
              locked = false;
              password = '';
              passwordError = undefined;
            }
          }
        >
          {#each zips as zip (zip.node_id)}
            <option value={zip.node_id}>{zip.name}</option>
          {/each}
        </select>
      </div>
      {#if locked}
        <Field
          label="Password of the zip"
          type="password"
          bind:value={password}
          error={passwordError}
          disabled={part !== null}
          autocomplete="off"
          helper="The added files are protected with it too."
        />
      {/if}
    {:else}
      <Field
        label="Name of the zip"
        bind:value={name}
        error={nameError}
        disabled={part !== null}
        autocomplete="off"
        spellcheck="false"
      />
      <label class="flex items-center gap-2 text-row">
        <input
          type="checkbox"
          class="size-4 accent-action"
          disabled={part !== null}
          bind:checked={protect}
        />
        Protect with a password
      </label>
      {#if protect}
        <Field
          label="Password"
          type="password"
          bind:value={password}
          error={passwordError}
          disabled={part !== null}
          autocomplete="new-password"
          helper="At least {MIN_PASSWORD} characters. A few random words are good."
        />
        <Field
          label="Password again"
          type="password"
          bind:value={repeated}
          error={repeatError}
          disabled={part !== null}
          autocomplete="new-password"
        />
        <ul class="flex list-disc flex-col gap-1 pl-5 text-small text-ink-2">
          <li>A forgotten password cannot be recovered, by us either.</li>
          <li>The names of the files stay visible; what is in them does not.</li>
          <li>It opens here and in 7-Zip or WinZip. The zip window of Windows cannot open it.</li>
          <li>The originals stay readable here. To hide files from the server, use a vault.</li>
        </ul>
      {/if}
    {/if}
  </form>
  {#if part !== null}
    <ProgressBar value={part * 100} label="Packing" />
  {/if}
</Modal>
