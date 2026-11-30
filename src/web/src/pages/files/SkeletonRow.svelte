<script lang="ts">
  import { Skeleton } from '$lib/ui';

  /** `placeholder`: a row for a page that is not loaded yet (marked so a test can tell it from a loading folder). */
  let { placeholder = false }: { placeholder?: boolean } = $props();
</script>

<!-- DESIGN §6: skeletons in the shape of a file row (52 px, a 40 px thumb block, a name bar and the meta bars). -->
<tr
  class="h-[52px] border-b border-line"
  aria-hidden="true"
  data-placeholder={placeholder || undefined}
>
  <td class="px-2"></td>
  <td class="px-2">
    <div class="flex items-center gap-3">
      <Skeleton class="size-10 flex-none" />
      <Skeleton class="h-3 w-2/5" />
    </div>
  </td>
  <td class="hidden px-2 sm:table-cell"><Skeleton class="ml-auto h-3 w-14" /></td>
  <td class="hidden px-2 md:table-cell"><Skeleton class="h-3 w-20" /></td>
  <td class="px-2"></td>
</tr>
