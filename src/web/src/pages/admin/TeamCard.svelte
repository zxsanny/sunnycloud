<script lang="ts">
  import { api, type AdminTeam, type AdminUserList, type ApiError } from '$lib/api';
  import { Button, Field, Modal } from '$lib/ui';
  import SectionError from '../account/SectionError.svelte';

  type User = AdminUserList['items'][number];
  type Role = 'viewer' | 'editor';

  interface Props {
    team: AdminTeam;
    /** The active users, to pick a person from. */
    people: User[];
    /** After a change: the list is read again. */
    onchanged: () => void;
    ondeleted: () => void;
  }

  let { team, people, onchanged, ondeleted }: Props = $props();

  const SELECT = 'h-10 rounded-control border border-line-strong bg-raised px-3 text-ink';

  let busy = $state(false);
  let error = $state<ApiError | null>(null);
  let failed = $state('');
  let renaming = $state(false);
  let newName = $state('');
  let adding = $state('');
  let addRole = $state<Role>('editor');
  let confirmDelete = $state(false);

  const outside = $derived(
    people.filter((person) => !team.members.some((member) => member.member_id === person.id)),
  );

  async function act(what: string, call: () => Promise<{ ok: boolean; error?: ApiError }>) {
    busy = true;
    error = null;
    const result = await call();
    busy = false;
    if (!result.ok) {
      failed = what;
      error = result.error ?? null;
      return false;
    }
    return true;
  }

  async function rename(event: SubmitEvent) {
    event.preventDefault();
    if (await act('The team was not renamed.', () => api.patchAdminTeam(team.id, newName.trim()))) {
      renaming = false;
      onchanged();
    }
  }

  async function add(event: SubmitEvent) {
    event.preventDefault();
    const id = adding;
    if (
      await act('The person was not added.', () => api.putAdminTeamMember(team.id, id, addRole))
    ) {
      adding = '';
      onchanged();
    }
  }

  async function setRole(memberId: string, role: Role) {
    if (
      await act('The role was not changed.', () => api.putAdminTeamMember(team.id, memberId, role))
    )
      onchanged();
  }

  async function remove(memberId: string) {
    if (
      await act('The person was not removed.', () => api.deleteAdminTeamMember(team.id, memberId))
    )
      onchanged();
  }

  async function deleteTeam() {
    if (await act('The team was not deleted.', () => api.deleteAdminTeam(team.id))) {
      confirmDelete = false;
      ondeleted();
    }
  }
</script>

<section
  class="flex flex-col gap-4 rounded-card border border-line bg-raised p-5"
  aria-labelledby="team-{team.id}"
  data-testid="team"
>
  <header class="flex flex-wrap items-center gap-3">
    {#if renaming}
      <form class="flex flex-1 flex-wrap items-end gap-2" onsubmit={rename}>
        <div class="min-w-[16rem] flex-1">
          <Field label="New name" bind:value={newName} />
        </div>
        <Button type="submit" variant="primary" loading={busy} disabled={newName.trim() === ''}
          >Save name</Button
        >
        <Button variant="ghost" onclick={() => (renaming = false)}>Cancel</Button>
      </form>
    {:else}
      <h2 id="team-{team.id}" class="flex-1 text-h3">{team.name}</h2>
      <Button
        size="sm"
        variant="ghost"
        onclick={() => {
          newName = team.name;
          renaming = true;
        }}>Rename</Button
      >
      <Button size="sm" variant="danger-ghost" onclick={() => (confirmDelete = true)}
        >Delete team</Button
      >
    {/if}
  </header>

  {#if error}
    <SectionError what={failed} {error} />
  {/if}

  {#if team.members.length === 0}
    <p class="text-row text-ink-2">No people yet. Add someone below.</p>
  {:else}
    <ul
      class="divide-y divide-line overflow-hidden rounded-card border border-line"
      aria-label="People in {team.name}"
    >
      {#each team.members as member (member.member_id)}
        <li class="flex flex-wrap items-center gap-3 px-4 py-3">
          <span class="flex-1 text-row font-semibold">{member.name}</span>
          <label class="sr-only" for="role-{team.id}-{member.member_id}"
            >What {member.name} may do</label
          >
          <select
            id="role-{team.id}-{member.member_id}"
            class={SELECT}
            value={member.role}
            disabled={busy}
            onchange={(event) => setRole(member.member_id, event.currentTarget.value as Role)}
          >
            <option value="viewer">Can view</option>
            <option value="editor">Can edit</option>
          </select>
          <Button
            size="sm"
            variant="danger-ghost"
            aria-label="Remove {member.name} from {team.name}"
            disabled={busy}
            onclick={() => remove(member.member_id)}>Remove</Button
          >
        </li>
      {/each}
    </ul>
  {/if}

  {#if outside.length > 0}
    <form class="flex flex-wrap items-end gap-2" onsubmit={add}>
      <div class="flex flex-col gap-1">
        <label class="text-small font-semibold" for="add-{team.id}">Add a person</label>
        <select id="add-{team.id}" class={SELECT} bind:value={adding}>
          <option value="" disabled>Choose a person</option>
          {#each outside as person (person.id)}
            <option value={person.id}>{person.display_name}</option>
          {/each}
        </select>
      </div>
      <div class="flex flex-col gap-1">
        <label class="text-small font-semibold" for="add-role-{team.id}">They may</label>
        <select id="add-role-{team.id}" class={SELECT} bind:value={addRole}>
          <option value="editor">Edit</option>
          <option value="viewer">View</option>
        </select>
      </div>
      <Button type="submit" variant="primary" loading={busy} disabled={adding === ''}>Add</Button>
    </form>
  {:else if team.members.length > 0}
    <p class="text-small text-ink-2">Everyone on this server is in this team.</p>
  {/if}
</section>

{#if confirmDelete}
  {#snippet footer()}
    <Button variant="ghost" onclick={() => (confirmDelete = false)}>Keep the team</Button>
    <Button variant="danger" loading={busy} onclick={deleteTeam}>Delete team and its files</Button>
  {/snippet}
  <Modal
    title="Delete {team.name}?"
    closeLabel="Close confirmation"
    onclose={() => (confirmDelete = false)}
    {footer}
  >
    <p class="text-row">
      The folder {team.name} and every file in it are deleted for everyone. Its people lose access at
      once. This cannot be undone.
    </p>
  </Modal>
{/if}
