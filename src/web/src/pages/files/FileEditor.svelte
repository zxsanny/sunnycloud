<script lang="ts">
  import type { NodeView } from '$lib/api';
  import { editorOf } from '$lib/files';
  import SheetEditor from './SheetEditor.svelte';
  import TextEditor from './TextEditor.svelte';
  import WordEditor from './WordEditor.svelte';

  /** The editor of a file, by its kind. */
  let props: {
    node: NodeView;
    shareId: string | null;
    onclose: () => void;
    onsaved?: () => void;
  } = $props();

  // The name may change while the file is open; its editor stays.
  // svelte-ignore state_referenced_locally
  const Editor = { text: TextEditor, sheet: SheetEditor, word: WordEditor }[
    editorOf(props.node) ?? 'text'
  ];
</script>

<Editor {...props} />
