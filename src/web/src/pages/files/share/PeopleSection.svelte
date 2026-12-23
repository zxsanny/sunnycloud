<script lang="ts">
  import Info from '@lucide/svelte/icons/info';
  import User from '@lucide/svelte/icons/user';
  import UserPlus from '@lucide/svelte/icons/user-plus';
  import { onMount } from 'svelte';
  import type { NodeView } from '$lib/api';
  import type { Access, ItemPeople } from '$lib/shares';
  import { Banner, Button, Field, Skeleton } from '$lib/ui';

  /** `vault`: the item is one of the person's vaults, shared with one passphrase (ADR-021). */
  let {
    people,
    kind,
    vault = false,
    onvault,
  }: {
    people: ItemPeople;
    kind: NodeView['kind'] | 'several';
    vault?: boolean;
    /** Leaves the dialog for the vault, where the passphrase is changed. */
    onvault?: () => void;
  } = $props();

  /** Somebody lost access to the vault here: they still know the passphrase. */
  let removedFromVault = $state(false);

  async function remove(member: string) {
    await people.remove(member);
    if (vault && people.failure === null) removedFromVault = true;
  }

  const SELECT = 'h-10 rounded-control border border-line-strong bg-raised px-3 text-ink';
  const LIST = 'divide-y divide-line overflow-hidden rounded-card border border-line';

  let name = $state('');
  let access = $state<Access>('viewer');

  onMount(() => {
    void people.load();
    void people.find('');
  });

  async function change(select: HTMLSelectElement, member: string, before: Access | null) {
    await people.share(member, select.value as Access);
    // The field shows what the server holds: a refused change is undone by hand, one whose answer was lost is kept.
    if (people.failure !== null)
      select.value = people.members.find((one) => one.member_id === member)?.role ?? before ?? '';
  }

  /** The name for a screen reader, with what tells the person apart from another of that name. */
  const spoken = (one: { name: string; joined_at: string | null }) =>
    [one.name, people.joined(one)].filter(Boolean).join(', ');
</script>

{#snippet who(one: { name: string; joined_at: string | null })}
  {@const joined = people.joined(one)}
  <span class="block truncate text-row">{one.name}</span>
  {#if joined}<span class="block truncate text-small text-ink-2">{joined}</span>{/if}
{/snippet}

{#snippet choices()}
  <option value="viewer">Can view</option>
  <option value="editor">Can edit</option>
{/snippet}

<section class="flex flex-col gap-3" aria-labelledby="people-h">
  <h3 id="people-h" class="text-h3">People</h3>
  <div class="flex flex-wrap items-start gap-3">
    <div class="min-w-0 flex-1 basis-52">
      <Field
        label="Find a person"
        bind:value={name}
        autocomplete="off"
        oninput={() => void people.find(name)}
      />
    </div>
    <div class="flex flex-col gap-1.5">
      <label class="text-small font-[650] text-ink" for="share-access">Access</label>
      <select id="share-access" class={SELECT} bind:value={access}>{@render choices()}</select>
    </div>
  </div>
  {#if people.searchFailed}
    <p class="text-small font-semibold text-danger" role="alert">
      The people could not be loaded. Type again to retry.
    </p>
  {:else if people.found !== null && people.candidates.length === 0}
    <p class="text-small text-ink-2">
      {name.trim() === '' ? 'There is nobody else to share with.' : 'Nobody else has this name.'}
    </p>
  {:else if people.candidates.length > 0}
    <ul class="{LIST} max-h-52 overflow-y-auto" aria-label="People to share with">
      {#each people.candidates as person (person.id)}
        <li class="flex items-center gap-3 px-4 py-2">
          <div class="min-w-0 flex-1">{@render who(person)}</div>
          <Button
            size="sm"
            aria-label="Share with {spoken(person)}"
            loading={people.busy === person.id}
            disabled={people.busy !== null}
            onclick={() => void people.share(person.id, access)}
          >
            <UserPlus class="size-4" aria-hidden="true" />Share
          </Button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if people.failure}
    <p class="text-small font-semibold text-danger" role="alert">{people.failure}</p>
  {/if}

  <p class="text-small text-ink-2 empty:hidden" role="status">
    {#if people.told?.emailed}
      {people.told.name} was told by email. Give them the passphrase yourself.
    {:else if people.told}
      {people.told.name} could not be told by email. Tell them yourself, and give them the passphrase.
    {/if}
  </p>

  <h4 id="access-h" class="text-small font-[650]">Who has access</h4>
  {#if people.status === 'loading'}
    <Skeleton class="h-12 w-full" />
  {:else if people.status === 'failed'}
    <Banner variant="danger">
      The people with access could not be loaded.
      {#snippet action()}
        <Button size="sm" onclick={() => void people.load()}>Try again</Button>
      {/snippet}
    </Banner>
  {:else if people.members.length === 0}
    <p class="text-small text-ink-2">Only you.</p>
  {:else}
    <ul class={LIST} aria-labelledby="access-h">
      {#each people.members as member (member.member_id)}
        <li class="flex flex-wrap items-center gap-3 px-4 py-2">
          <User class="size-4 flex-none text-ink-2" aria-hidden="true" />
          <!-- The basis keeps the name readable on a phone: the controls move to a line of their own. -->
          <div class="min-w-0 flex-1 basis-40">
            {@render who(member)}
            {#if member.on < people.items.length}
              <span class="block text-small text-ink-2"
                >{member.on} of {people.items.length} items</span
              >
            {/if}
          </div>
          <select
            class={SELECT}
            aria-label="Access of {spoken(member)}"
            value={member.role ?? ''}
            disabled={people.busy !== null}
            onchange={(event) => void change(event.currentTarget, member.member_id, member.role)}
          >
            {#if member.role === null}<option value="" disabled>Different access</option>{/if}
            {@render choices()}
          </select>
          <Button
            variant="danger-ghost"
            size="sm"
            aria-label="Remove {spoken(member)}"
            disabled={people.busy !== null}
            onclick={() => void remove(member.member_id)}
          >
            Remove
          </Button>
        </li>
      {/each}
    </ul>
  {/if}
  {#if removedFromVault}
    <Banner variant="warning">
      They no longer reach the vault, but they still know its passphrase and may have kept what they
      opened. Change the passphrase to be safe.
      {#snippet action()}
        <Button size="sm" onclick={onvault}>Change the passphrase</Button>
      {/snippet}
    </Banner>
  {/if}
  <p class="flex items-start gap-2 text-small text-ink-2">
    <Info class="mt-0.5 size-4 flex-none" aria-hidden="true" />
    {#if vault}
      People you share the vault with open it with its passphrase, which you tell them, and can keep
      what they open. People who can edit also add, rename, move and delete in it, for good. What
      they add uses your storage.
    {:else if kind === 'several'}
      The person gets the same access to every selected item. People who can edit can replace the
      files and delete what is in the folders, for good. The items stay yours and use your storage.
    {:else if kind === 'folder'}
      People who can edit can also delete what is in this folder, for good. The folder stays yours:
      what they add uses your storage and is deleted with your account.
    {:else}
      People who can edit can replace the content of this file. The file stays yours: it uses your
      storage and is deleted with your account.
    {/if}
  </p>
</section>
