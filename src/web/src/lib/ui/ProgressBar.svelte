<script lang="ts">
  interface Props {
    /** 0 to 100; values outside are clamped. */
    value: number;
    label: string;
    /** DESIGN.md section 5: a paused bar switches to the warning colour (the caller adds the icon and text). */
    paused?: boolean;
    class?: string;
  }

  let { value, label, paused = false, class: extra = '' }: Props = $props();

  const percent = $derived(Math.min(100, Math.max(0, Math.round(value))));
</script>

<!-- The fill is an SVG rect sized by its width attribute: no style attribute, so nothing for the CSP to block. -->
<div
  class="h-1.5 overflow-hidden rounded-full bg-sunken {extra}"
  role="progressbar"
  aria-valuenow={percent}
  aria-valuemin={0}
  aria-valuemax={100}
  aria-label={label}
  data-paused={paused || undefined}
>
  <svg class="block size-full" aria-hidden="true">
    <rect class={paused ? 'fill-warning' : 'fill-action'} width="{percent}%" height="100%" rx="3" />
  </svg>
</div>
