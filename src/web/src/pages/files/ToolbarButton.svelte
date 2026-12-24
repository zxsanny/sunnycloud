<script lang="ts">
  import type { ComponentProps } from 'svelte';
  import type { LucideIcon } from '@lucide/svelte';
  import { Button } from '$lib/ui';

  interface Props extends Omit<ComponentProps<typeof Button>, 'children' | 'class'> {
    icon: LucideIcon;
    label: string;
  }

  let { icon: Icon, label, ...rest }: Props = $props();
</script>

<!--
  Icon and label. In a toolbar (`@container`) narrower than 56rem only the icon stays, and the label becomes a caption
  below the button on hover and keyboard focus. It is the same element in both, so the button always has its name.
-->
<Button {...rest} class="group relative @max-4xl:w-10 @max-4xl:px-0">
  <Icon class="size-4" aria-hidden="true" />
  <span
    class="@max-4xl:pointer-events-none @max-4xl:absolute @max-4xl:top-full @max-4xl:right-0 @max-4xl:mt-2 @max-4xl:rounded-control @max-4xl:bg-ink @max-4xl:px-2 @max-4xl:py-1 @max-4xl:text-small @max-4xl:text-surface @max-4xl:opacity-0 @max-4xl:shadow-popup @max-4xl:transition-opacity @max-4xl:group-hover:opacity-100 @max-4xl:group-focus-visible:opacity-100"
    >{label}</span
  >
</Button>
