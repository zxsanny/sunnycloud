<script lang="ts">
  import { Field } from '$lib/ui';
  import { sameWords, wordCount } from './words';

  // The check that the person has the six words: typed, not pasted, since the copy is what is being checked.
  let {
    words,
    typed = $bindable(''),
    error,
  }: { words: string; typed: string; error?: string } = $props();

  let pasted = $state(false);
  const wrong = $derived(wordCount(typed) >= wordCount(words) && !sameWords(typed, words));

  function refusePaste(event: ClipboardEvent) {
    event.preventDefault();
    pasted = true;
  }
</script>

<p>Type the six words in the same order, to check that you have them. Capitals do not matter.</p>
<Field
  label="The six words"
  bind:value={typed}
  mono
  autocomplete="off"
  autocapitalize="none"
  spellcheck={false}
  onpaste={refusePaste}
  helper={pasted
    ? 'Type them here: pasting is off, because this checks that you have them.'
    : undefined}
  error={wrong ? 'These are not the same six words. Go back to see them again.' : error}
/>
