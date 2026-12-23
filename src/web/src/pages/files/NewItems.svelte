<script lang="ts">
  import type { NodeView } from '$lib/api';
  import type { MenuPlace } from './browse';
  import type { NewKind } from './newItem';
  import NewItemDialog from './NewItemDialog.svelte';
  import NewItemMenu from './NewItemMenu.svelte';

  /** The menu of the empty space, open at `place`, and the dialog that makes `kind`. */
  let {
    place = $bindable(),
    kind = $bindable(),
    oncreated,
  }: {
    place: MenuPlace | null;
    kind: NewKind | null;
    oncreated: (node: NodeView) => void;
  } = $props();
</script>

{#if place}
  {#key place}
    <NewItemMenu {place} onchoose={(chosen) => (kind = chosen)} onclose={() => (place = null)} />
  {/key}
{/if}
{#if kind}
  <NewItemDialog {kind} {oncreated} onclose={() => (kind = null)} />
{/if}
