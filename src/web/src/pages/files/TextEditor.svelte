<script lang="ts">
  import type { Attachment } from 'svelte/attachments';
  import type { NodeView } from '$lib/api';
  import type { LiveFile, LiveOptions, TakenBack, TextView } from '$lib/live';
  import { Banner, Button, CopyButton } from '$lib/ui';
  import LiveDialog from './LiveDialog.svelte';

  interface Props {
    node: NodeView;
    /** The share that gives access to the file; null for the person's own. */
    shareId?: string | null;
    onclose: () => void;
    /** Brings the page behind the editor up to date. */
    onsaved?: () => void;
    /** Tests give a socket of their own. */
    socket?: LiveOptions['socket'];
  }

  let { node, ...rest }: Props = $props();

  const ENDED = {
    NotText:
      'This file is not plain text, or it is over 2 MB, so it cannot be edited here. Download it to open it.',
  };
  const TAKEN_BACK: Record<TakenBack['why'], string> = {
    TooLarge: 'The file would be over 2 MB with your last changes, so they were taken back.',
    ReadOnly: 'You may only read this file now, so your last changes were taken back.',
  };
  const TROUBLE = {
    NoSpace:
      'There is no space left. The text is kept on the server and saved as soon as there is.',
    Gone: 'The file was deleted. Copy the text from here if you need it.',
    Other: 'The text is kept on the server, which tries again.',
  };

  let live = $state.raw<LiveFile | null>(null);
  let editor: typeof TextView | null = null;

  async function start(options: LiveOptions) {
    const { LiveFile, TextView } = await import('$lib/live');
    editor = TextView;
    live = new LiveFile(options);
    return live;
  }

  /** The editor of the text on the page. It is made anew when the room, and with it the text, is another one. */
  const textView: Attachment<HTMLElement> = (host) => {
    const text = live?.text;
    if (!live || !text || !editor) return;
    const file = live;
    const view = new editor(host, {
      text,
      name: node.name,
      moveCursor: (cursor) => file.moveCursor(cursor),
    });
    view.focus();
    $effect(() => view.setEditable(file.mayEdit));
    $effect(() => view.showPeople(new Map(file.people)));
    return () => view.destroy();
  };
</script>

<LiveDialog {node} {...rest} {start} ended={ENDED} trouble={TROUBLE}>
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
  {/snippet}
  <div
    class="min-h-0 w-full flex-1 overflow-hidden rounded-card border border-line bg-surface"
    {@attach textView}
  ></div>
</LiveDialog>
