<script lang="ts">
  import type { NodeView } from '$lib/api';
  import type { LiveOptions } from '$lib/live';
  import type { LiveSheet, Problem } from '$lib/live/sheet';
  import { Banner, Button } from '$lib/ui';
  import LiveDialog from './LiveDialog.svelte';
  import type { SealedFile } from './sealedFile';
  import type { SheetDesk } from './sheet';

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
      'This workbook cannot be edited here: it is protected with a password, damaged or too large. Download it to open it.',
    Failed: 'The workbook could not be shown. Reload the page, or download it to open it.',
    NotStored: 'Your last changes could not be saved.',
  };
  const TROUBLE = {
    Gone: 'The file was deleted. Download it from here if you need it.',
  };
  const PROBLEMS: Record<Exclude<Problem['why'], 'impossible' | 'typed'>, string> = {
    gone: 'Your last change was not made: somebody deleted the place it was for.',
    changed: 'This cannot be undone: somebody has changed the same cells since.',
    old: 'This cannot be undone any more: too much has been changed since.',
    tooLarge: 'That is too much at once. Do it in smaller parts.',
    readOnly: 'You may only read this file now, so your last changes were taken back.',
    lost: 'The workbook was loaded again. Your last change may be missing, so look whether it is there.',
    notCopied:
      'The cells could not be copied. There may be too many, or the browser did not allow it.',
  };

  let live = $state.raw<LiveSheet | null>(null);
  let Sheet = $state.raw<typeof SheetDesk | null>(null);
  const problem = $derived.by(() => {
    const said = live?.problem;
    if (!said) return null;
    if (said.why === 'typed') {
      return `The workbook was loaded again while you were typing. This was not entered: “${said.text}”`;
    }
    if (said.why !== 'impossible') return PROBLEMS[said.why];
    return `This workbook does not allow that change, and nothing was changed. (${said.reason})`;
  });

  async function start(options: LiveOptions) {
    const { LiveSheet, SheetDesk } = await import('./sheet');
    Sheet = SheetDesk;
    live = new LiveSheet(options);
    return live;
  }
</script>

<LiveDialog {node} {...rest} {start} ended={ENDED} trouble={TROUBLE} wide>
  {#snippet banners()}
    {#if problem}
      <Banner variant="warning">
        {problem}
        {#snippet action()}
          <Button size="sm" onclick={() => live && (live.problem = null)}>Dismiss</Button>
        {/snippet}
      </Banner>
    {/if}
  {/snippet}
  {#if live && Sheet}
    <Sheet {live} />
  {/if}
</LiveDialog>
