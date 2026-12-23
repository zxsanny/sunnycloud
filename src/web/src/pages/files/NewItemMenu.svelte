<script lang="ts">
  import FilePlus from '@lucide/svelte/icons/file-plus';
  import FileSpreadsheet from '@lucide/svelte/icons/file-spreadsheet';
  import FileText from '@lucide/svelte/icons/file-text';
  import FolderPlus from '@lucide/svelte/icons/folder-plus';
  import { MENU_ITEM } from '$lib/ui';
  import type { MenuPlace } from './browse';
  import MenuPopup from './MenuPopup.svelte';
  import { NEW_FILES, type NewKind } from './newItem';

  /** The menu of a right click beside the entries (AZ-4762). */
  let {
    place,
    onchoose,
    onclose,
  }: { place: MenuPlace; onchoose: (kind: NewKind) => void; onclose: () => void } = $props();

  const ITEMS = [
    { kind: 'text', text: NEW_FILES.text.title, Icon: FilePlus },
    { kind: 'docx', text: NEW_FILES.docx.title, Icon: FileText },
    { kind: 'xlsx', text: NEW_FILES.xlsx.title, Icon: FileSpreadsheet },
    { kind: 'folder', text: 'New Folder', Icon: FolderPlus },
  ] as const;
</script>

<MenuPopup {place} label="New in this folder" {onclose}>
  {#snippet children(choose)}
    {#each ITEMS as { kind, text, Icon } (kind)}
      <button
        type="button"
        class={MENU_ITEM}
        role="menuitem"
        onclick={() => choose(() => onchoose(kind))}
      >
        <Icon class="size-4" aria-hidden="true" />{text}
      </button>
    {/each}
  {/snippet}
</MenuPopup>
