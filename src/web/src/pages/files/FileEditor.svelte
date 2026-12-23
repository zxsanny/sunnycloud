<script lang="ts">
  import type { ComponentProps } from 'svelte';
  import { isWordFile } from '$lib/files';
  import TextEditor from './TextEditor.svelte';
  import WordEditor from './WordEditor.svelte';

  let { node, ...rest }: ComponentProps<typeof WordEditor> = $props();
</script>

{#if isWordFile(node)}<WordEditor {node} {...rest} />{:else}<TextEditor {node} {...rest} />{/if}
