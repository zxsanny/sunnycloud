<script lang="ts">
  import type { Component, Snippet } from 'svelte';
  import type { HTMLAttributes } from 'svelte/elements';

  type Icon = Component<{ class?: string; 'aria-hidden'?: boolean | 'true' | 'false' }>;

  /** A status chip always carries an icon: colour alone never tells the state (DESIGN.md section 5). */
  type Look =
    | { variant?: 'neutral' | 'highlight' | 'info'; icon?: Icon }
    | { variant: 'success' | 'warning' | 'danger'; icon: Icon };

  type Props = Look & Omit<HTMLAttributes<HTMLSpanElement>, 'children'> & { children: Snippet };

  let { variant = 'neutral', icon: Icon, children, class: extra = '', ...rest }: Props = $props();

  const tones = {
    neutral: 'bg-sunken text-ink-2',
    highlight: 'bg-sun-fill text-sun-on',
    info: 'bg-action-subtle text-action-on-subtle',
    success: 'bg-success-bg text-success',
    warning: 'bg-warning-bg text-warning-on',
    danger: 'bg-danger-bg text-danger-on',
  };
</script>

<span
  {...rest}
  class="inline-flex h-6 items-center gap-1 rounded-full px-2 text-label whitespace-nowrap {tones[
    variant
  ]} {extra}"
>
  {#if Icon}<Icon class="size-3.5 flex-none" aria-hidden="true" />{/if}
  {@render children()}
</span>
