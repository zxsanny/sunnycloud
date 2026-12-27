<script lang="ts">
  import type { NodeView } from '$lib/api';
  import type { LiveOptions, LiveWord, TakenBack, WordView } from '$lib/live';
  import { Banner, Button, CopyButton } from '$lib/ui';
  import LiveDialog from './LiveDialog.svelte';
  import type { SealedFile } from './sealedFile';

  interface Props {
    node: NodeView;
    /** The share that gives access to the file; null for the person's own. */
    shareId?: string | null;
    onclose: () => void;
    /** Brings the page behind the editor up to date. */
    onsaved?: () => void;
    /** Set for a file of a vault. */
    sealed?: SealedFile;
  }

  let { node, ...rest }: Props = $props();

  const ENDED = {
    NotText:
      'This Word file cannot be edited here without losing a part of it. Download it to open it.',
    Failed: 'The document could not be opened. Reload the page, or download the file.',
  };
  const TAKEN_BACK: Record<TakenBack['why'], string> = {
    TooLarge: 'Your last changes were too large to send, so they were taken back.',
    ReadOnly: 'You may only read this file now, so your last changes were taken back.',
  };
  const TROUBLE = {
    Loss: 'The last change cannot be saved into a Word file. Undo it, and the rest is saved.',
  };

  let live = $state.raw<LiveWord | null>(null);
  let code = $state.raw<typeof import('$lib/live/word') | null>(null);
  let view = $state.raw<WordView | null>(null);

  async function start(options: LiveOptions) {
    code = await import('$lib/live/word');
    live = new code.LiveWord(options);
    return live;
  }
</script>

<LiveDialog {node} {...rest} {start} wide ended={ENDED} trouble={TROUBLE}>
  {#snippet banners()}
    {#if live?.takenBack}
      <Banner variant="info">
        {TAKEN_BACK[live.takenBack.why]}
        {#snippet action()}
          <CopyButton text={live?.takenBack?.text ?? ''} label="Copy the text with them" />
          <Button size="sm" onclick={() => live && (live.takenBack = null)}>Dismiss</Button>
        {/snippet}
      </Banner>
    {/if}
    {#if live?.ended === 'NotStored' && live.word}
      {@const { word } = live}
      <div><CopyButton text={word.text()} label="Copy the text" /></div>
    {/if}
    {#if view?.broken}
      <Banner variant="danger">
        The document cannot be shown any more. Close it and open it again.
      </Banner>
    {/if}
  {/snippet}
  {#snippet toolbar()}
    {#if code && view?.editable}<code.WordToolbar {view} />{/if}
  {/snippet}
  <div class="relative min-h-0 w-full flex-1 overflow-hidden rounded-card border border-line">
    {#if live?.word && code}
      {#key live.word}
        <code.WordPages {live} word={live.word} name={rest.sealed?.label ?? node.name} bind:view />
      {/key}
    {/if}
  </div>
</LiveDialog>
