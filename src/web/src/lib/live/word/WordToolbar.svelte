<script lang="ts">
  import AlignCenter from '@lucide/svelte/icons/text-align-center';
  import AlignJustify from '@lucide/svelte/icons/text-align-justify';
  import AlignLeft from '@lucide/svelte/icons/text-align-start';
  import AlignRight from '@lucide/svelte/icons/text-align-end';
  import Bold from '@lucide/svelte/icons/bold';
  import Italic from '@lucide/svelte/icons/italic';
  import Link from '@lucide/svelte/icons/link';
  import List from '@lucide/svelte/icons/list';
  import ListOrdered from '@lucide/svelte/icons/list-ordered';
  import Redo from '@lucide/svelte/icons/redo-2';
  import Underline from '@lucide/svelte/icons/underline';
  import Undo from '@lucide/svelte/icons/undo-2';
  import type { Component } from 'svelte';
  import { Button } from '$lib/ui';
  import type { Edits } from './edits';
  import type { WordView } from './view.svelte';

  let { view }: { view: WordView } = $props();

  const shape = $derived(view.shape);
  const styles = $derived(view.word.styles);
  let address = $state<string | null>(null);
  let problem = $state('');

  const act = (edit: (edits: Edits) => unknown) => {
    view.edit(edit);
    view.focus();
  };

  interface Tool {
    label: string;
    icon: Component<{ class?: string }>;
    on?: boolean;
    edit: (edits: Edits) => unknown;
  }

  const groups = $derived<Tool[][]>([
    [
      { label: 'Undo', icon: Undo, edit: (edits) => edits.undo() },
      { label: 'Redo', icon: Redo, edit: (edits) => edits.redo() },
    ],
    [
      { label: 'Bold', icon: Bold, on: shape?.marks.bold, edit: (e) => e.toggle('bold') },
      { label: 'Italic', icon: Italic, on: shape?.marks.italic, edit: (e) => e.toggle('italic') },
      {
        label: 'Underline',
        icon: Underline,
        on: shape?.marks.underline,
        edit: (e) => e.toggle('underline'),
      },
    ],
    (
      [
        ['Align left', AlignLeft, 'left'],
        ['Centre', AlignCenter, 'center'],
        ['Align right', AlignRight, 'right'],
        ['Justify', AlignJustify, 'both'],
      ] as const
    ).map(([label, icon, to]) => ({
      label,
      icon,
      on: shape?.alignment === to,
      edit: (edits: Edits) => edits.align(to),
    })),
    [
      {
        label: 'Bulleted list',
        icon: List,
        on: shape?.list === 'bullet',
        edit: (e) => e.toggleList('bullet'),
      },
      {
        label: 'Numbered list',
        icon: ListOrdered,
        on: shape?.list === 'numbered',
        edit: (e) => e.toggleList('numbered'),
      },
    ],
  ]);

  function setLink(href: string | null) {
    const declined = view.edit((edits) => edits.link(href));
    problem = {
      LinkNeedsText: 'Select the words of the link first.',
      LinkNeedsPlainText:
        'A link needs plain words: no picture, field or suggested change in them.',
      none: '',
    }[declined ?? 'none'];
    if (declined) return;
    address = null;
    view.focus();
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    const text = (address ?? '').trim();
    if (text === '') return setLink(null);
    const href = /^(https?:|mailto:|#)/i.test(text) ? text : `https://${text}`;
    if (!href.startsWith('#') && !URL.canParse(href)) problem = 'This is not an address.';
    else setLink(href);
  }
</script>

<div class="flex flex-wrap items-center gap-1" role="toolbar" aria-label="Formatting">
  {#if styles.length > 0}
    <select
      class="h-8 max-w-44 rounded-control border border-line-strong bg-raised px-2 text-small text-ink"
      aria-label="Style"
      value={shape?.style ?? ''}
      onchange={(event) => {
        const style = event.currentTarget.value;
        act((edits) => edits.setStyle(style));
      }}
    >
      {#each styles as { id, name } (id)}<option value={id}>{name}</option>{/each}
    </select>
  {/if}
  {#each groups as group, index (index)}
    {#if index > 0 || styles.length > 0}
      <span class="mx-1 h-5 w-px bg-line" aria-hidden="true"></span>
    {/if}
    {#each group as { label, icon: Icon, on, edit } (label)}
      <button
        type="button"
        class="grid size-8 place-items-center rounded-control hover:bg-hover aria-pressed:bg-action-subtle aria-pressed:text-action-on-subtle"
        aria-label={label}
        title={label}
        aria-pressed={on}
        onclick={() => act(edit)}
      >
        <Icon class="size-4" />
      </button>
    {/each}
  {/each}
  <button
    type="button"
    class="grid size-8 place-items-center rounded-control hover:bg-hover aria-pressed:bg-action-subtle aria-pressed:text-action-on-subtle"
    aria-label="Link"
    title="Link"
    aria-pressed={Boolean(shape?.link)}
    aria-expanded={address !== null}
    onclick={() => {
      problem = '';
      address = address === null ? (shape?.link ?? '') : null;
    }}
  >
    <Link class="size-4" />
  </button>
  {#if address !== null}
    <form class="flex items-center gap-1" onsubmit={submit}>
      <input
        class="h-8 w-56 rounded-control border border-line-strong bg-raised px-2 text-small text-ink"
        aria-label="Address of the link"
        placeholder="https://"
        {@attach (input) => input.focus()}
        bind:value={address}
      />
      <Button size="sm" type="submit">Set</Button>
      {#if shape?.link}
        <Button size="sm" variant="ghost" onclick={() => setLink(null)}>Remove link</Button>
      {/if}
    </form>
  {/if}
  {#if problem}<p class="text-small text-danger" role="alert">{problem}</p>{/if}
</div>
