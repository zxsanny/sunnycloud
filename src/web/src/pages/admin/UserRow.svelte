<script lang="ts">
  import Shield from '@lucide/svelte/icons/shield';
  import { formatBytes, formatDate } from '$lib/format';
  import { Button, ProgressBar } from '$lib/ui';
  import type { AdminUser } from './UserList.svelte';
  import { signInCheckText, userName } from './view';

  interface Props {
    user: AdminUser;
    isSelf: boolean;
    busy: boolean;
    onchange: (
      user: AdminUser,
      change: { role?: 'user' | 'admin'; state?: 'active' | 'disabled' },
    ) => void;
    ondelete: (user: AdminUser) => void;
  }

  let { user, isSelf, busy, onchange, ondelete }: Props = $props();

  const deleting = $derived(user.state === 'deleting');
  const percent = $derived(
    user.limit ? Math.min(100, Math.round((user.used / user.limit) * 100)) : null,
  );
</script>

<tr class="border-t border-line align-top">
  <td class="px-4 py-3">
    {#if userName(user) !== user.id}
      <span class="block text-row" data-testid="user-name">{userName(user)}</span>
      <span class="block font-code text-small break-all text-ink-2" data-testid="user-id"
        >{user.id}</span
      >
    {:else}
      <span class="block font-code text-small break-all" data-testid="user-id">{user.id}</span>
    {/if}
    {#if isSelf}<span class="text-small text-ink-2">(you)</span>{/if}
    {#if deleting}
      <span class="block text-small text-ink-2">Removing data…</span>
    {/if}
    {#if user.sign_in_check.state === 'refused'}
      <span class="block text-small text-ink-2 lg:hidden"
        >{signInCheckText(user.sign_in_check)}</span
      >
    {/if}
  </td>
  <td class="px-4 py-3">
    {#if user.role === 'admin'}
      <span
        class="inline-flex items-center gap-1 rounded-full bg-sun-fill px-2 py-0.5 text-small font-semibold text-sun-on"
        ><Shield class="size-3.5" aria-hidden="true" />Admin</span
      >
    {:else}
      <span class="rounded-full bg-sunken px-2 py-0.5 text-small font-semibold">User</span>
    {/if}
  </td>
  <td class="px-4 py-3 text-small font-semibold">
    {user.state === 'active' ? 'Active' : user.state === 'disabled' ? 'Deactivated' : 'Deleting'}
  </td>
  <td class="hidden px-4 py-3 text-small tabular-nums lg:table-cell">
    {#if deleting}
      —
    {:else}
      {formatBytes(user.used)}
      {#if user.limit}
        / {formatBytes(user.limit)}
        <ProgressBar class="mt-1 w-24" value={percent ?? 0} label="Storage used" />
      {:else}
        <span class="text-ink-2">· no own limit</span>
      {/if}
    {/if}
  </td>
  <td class="hidden px-4 py-3 text-small tabular-nums lg:table-cell">
    {user.last_login ? formatDate(user.last_login) : 'Never'}
    <span class="block text-ink-2" data-testid="sign-in-check"
      >{signInCheckText(user.sign_in_check)}</span
    >
  </td>
  <td class="px-4 py-3">
    {#if !deleting}
      <div class="flex flex-wrap justify-end gap-1">
        {#if user.state === 'active' && user.sign_in_check.state === 'refused'}
          <Button
            size="sm"
            variant="ghost"
            disabled={busy}
            onclick={() => onchange(user, { state: 'active' })}>Let back in</Button
          >
        {/if}
        <Button
          size="sm"
          variant="ghost"
          disabled={busy}
          onclick={() => onchange(user, { role: user.role === 'admin' ? 'user' : 'admin' })}
          >{user.role === 'admin' ? 'Make user' : 'Make admin'}</Button
        >
        <Button
          size="sm"
          variant="ghost"
          disabled={busy}
          onclick={() => onchange(user, { state: user.state === 'active' ? 'disabled' : 'active' })}
          >{user.state === 'active' ? 'Deactivate' : 'Reactivate'}</Button
        >
        {#if !isSelf}
          <Button
            size="sm"
            variant="danger-ghost"
            disabled={busy}
            aria-label="Delete {userName(user)}"
            onclick={() => ondelete(user)}>Delete…</Button
          >
        {/if}
      </div>
    {/if}
  </td>
</tr>
