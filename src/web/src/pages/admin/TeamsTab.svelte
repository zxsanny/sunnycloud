<script lang="ts">
  import { onMount } from 'svelte';
  import { api, type AdminTeam, type AdminUserList, type ApiError } from '$lib/api';
  import { Button, EmptyState, Field, Skeleton } from '$lib/ui';
  import SectionError from '../account/SectionError.svelte';
  import { errorText } from '../account/view';
  import TeamCard from './TeamCard.svelte';

  type User = AdminUserList['items'][number];

  let teams = $state<AdminTeam[] | null>(null);
  let people = $state<User[]>([]);
  let loadError = $state<ApiError | null>(null);
  let name = $state('');
  let creating = $state(false);
  let createError = $state<ApiError | null>(null);

  async function load() {
    loadError = null;
    const [listed, users] = await Promise.all([api.getAdminTeams(), api.getAdminUsers(0, 500)]);
    if (!listed.ok) {
      loadError = listed.error;
      return;
    }
    teams = listed.value.items;
    if (users.ok) people = users.value.items.filter((user) => user.state === 'active');
  }

  async function create(event: SubmitEvent) {
    event.preventDefault();
    creating = true;
    createError = null;
    const result = await api.postAdminTeam(name.trim());
    creating = false;
    if (!result.ok) {
      createError = result.error;
      return;
    }
    name = '';
    teams = [...(teams ?? []), result.value].sort((a, b) => a.name.localeCompare(b.name));
  }

  onMount(() => void load());
</script>

<div id="teams-panel" role="tabpanel" aria-labelledby="teams-tab" class="flex flex-col gap-5">
  <p class="max-w-[72ch] text-row text-ink-2">
    A team has one folder. The people you add find it under <strong>Shared with me</strong> and can view
    or edit it. Its files belong to the team: they stay when someone leaves, and they use the space everyone
    shares.
  </p>

  <form
    class="flex flex-col gap-3 rounded-card border border-line bg-raised p-5 lg:flex-row lg:items-start"
    onsubmit={create}
  >
    <div class="flex-1">
      <Field
        label="Team name"
        placeholder="Family"
        bind:value={name}
        helper="Also the name of the team's folder."
        error={createError ? errorText(createError) : undefined}
      />
    </div>
    <div class="lg:pt-[26px]">
      <Button type="submit" variant="primary" loading={creating} disabled={name.trim() === ''}
        >Create team</Button
      >
    </div>
  </form>

  {#if loadError}
    <SectionError what="The teams could not be loaded." error={loadError} onretry={load} />
  {:else if teams === null}
    <div
      class="flex flex-col gap-3 rounded-card border border-line bg-raised p-4"
      aria-busy="true"
      aria-label="Loading teams"
    >
      <Skeleton class="h-10 w-full" />
    </div>
  {:else if teams.length === 0}
    <div class="rounded-card border border-line bg-raised">
      <EmptyState title="No teams yet">
        Create one above, for example "Family", then add the people who share it.
      </EmptyState>
    </div>
  {:else}
    {#each teams as team (team.id)}
      <TeamCard
        {team}
        {people}
        onchanged={load}
        ondeleted={() => (teams = (teams ?? []).filter((other) => other.id !== team.id))}
      />
    {/each}
  {/if}
</div>
