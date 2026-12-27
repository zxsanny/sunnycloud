<script lang="ts">
  import type { NodeView } from '$lib/api';
  import { editorOf, isZip } from '$lib/files';
  import SheetEditor from './SheetEditor.svelte';
  import TextEditor from './TextEditor.svelte';
  import WordEditor from './WordEditor.svelte';
  import ZipDialog from './zip/ZipDialog.svelte';

  /** The editor of a file, by its kind; a zip opens as the list of what is in it. */
  let props: {
    node: NodeView;
    shareId: string | null;
    onclose: () => void;
    onsaved?: () => void;
  } = $props();

  // The name may change while the file is open; its editor stays.
  // svelte-ignore state_referenced_locally
  const Editor = isZip(props.node)
    ? ZipDialog
    : { text: TextEditor, sheet: SheetEditor, word: WordEditor }[editorOf(props.node) ?? 'text'];
</script>

<Editor {...props} />
