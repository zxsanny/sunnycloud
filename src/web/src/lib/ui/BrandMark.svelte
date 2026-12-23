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
      d="M15.3 6.3 13.4 4.4M20.5 4.1V1.5M25.7 6.3 27.6 4.4M27.9 11.5h2.6"
      stroke-width="1.8"
      stroke-linecap="round"
    />
    <path
      class="fill-action"
      d="M9 26a6 6 0 0 1-.7-11.96A8 8 0 0 1 23.6 15.6 5.2 5.2 0 0 1 23 26z"
    />
  </svg>
  <span class={wordClass}>sunnycloud</span>
</span>
