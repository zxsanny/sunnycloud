<script lang="ts">
  /** `wordClass` styles the wordmark alone, for example to hide it in the 72 px icon rail. */
  let { class: extra = '', wordClass = '' }: { class?: string; wordClass?: string } = $props();
</script>

<span
  class="inline-flex items-center gap-2.5 text-[1.125rem] font-extrabold tracking-tight {extra}"
>
  <svg class="size-[30px] flex-none" viewBox="0 0 32 32" aria-hidden="true">
    <circle class="fill-sun" cx="20.5" cy="11.5" r="5.5" />
    <path
      class="stroke-sun"
      d="M22.27 4.42 22.63 2.96M26.76 7.74 28.04 6.97M27.58 13.27 29.04 13.63"
      stroke-width="1.5"
      stroke-linecap="round"
    />
    <path
      class="fill-action"
      d="M9 26a6 6 0 0 1-.7-11.96A8 8 0 0 1 23.6 15.6 5.2 5.2 0 0 1 23 26z"
    />
  </svg>
  <span class={wordClass}>sunnycloud</span>
</span>
