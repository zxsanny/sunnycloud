<script lang="ts">
  import type { Attachment } from 'svelte/attachments';
  import { PERSON_COLOURS } from '../people';
  import type { WordDocument } from './document';
  import { Keyboard } from './keyboard';
  import type { LiveWord } from './liveWord.svelte';
  import { WordView, type Box } from './view.svelte';

  interface Props {
    live: LiveWord;
    word: WordDocument;
    name: string;
    view: WordView | null;
  }

  let { live, word, name, view = $bindable() }: Props = $props();

  let focused = $state(false);
  let dragged = false;

  const pages: Attachment<HTMLElement> = (scroller) => {
    const made = new WordView(word, scroller, (cursor) => live.moveCursor(cursor));
    view = made;
    const sized = new ResizeObserver(made.redraw);
    sized.observe(scroller);
    $effect(() => {
      made.editable = live.mayEdit;
    });
    $effect(() => made.showPeople(new Map(live.people)));
    return () => {
      sized.disconnect();
      made.destroy();
      if (view === made) view = null;
    };
  };

  const typing: Attachment<HTMLTextAreaElement> = (element) => {
    if (!view) return;
    // The checker does not know it on a text box.
    element.setAttribute('aria-description', 'After Control+M, Tab moves on.');
    const keyboard = new Keyboard(element, view);
    const shown = view;
    $effect(() => {
      void shown.drawn;
      keyboard.sync();
    });
    shown.focus = () => element.focus({ preventScroll: true });
    shown.focus();
  };

  const at = (element: HTMLElement, { x, y, width, height }: Box) => {
    element.style.transform = `translate(${x}px, ${y}px)`;
    element.style.width = `${width}px`;
    element.style.height = `${height}px`;
  };
  /** Through the style object: the CSP allows no style attribute. */
  const placed =
    (where: Box): Attachment<HTMLElement> =>
    (element) =>
      at(element, where);

  function pointerdown(event: PointerEvent & { currentTarget: HTMLElement }) {
    if (!view || event.button !== 0) return;
    // A finger scrolls; where it only taps, `click` follows.
    if (event.pointerType === 'touch') return;
    const place = view.placeAt(event.clientX, event.clientY);
    // The scroll bar is not the page.
    if (event.offsetX > event.currentTarget.clientWidth) return;
    event.preventDefault();
    view.focus();
    if (!place) return;
    if (event.ctrlKey || event.metaKey) return follow(event);
    const anchor = event.shiftKey ? word.selection?.anchor : undefined;
    view.select(anchor?.story === place.story ? anchor : place, place);
    dragged = true;
    event.currentTarget.setPointerCapture(event.pointerId);
  }

  function pointermove(event: PointerEvent) {
    if (!dragged || !view) return;
    const place = view.placeAt(event.clientX, event.clientY);
    const anchor = word.selection?.anchor;
    if (place && anchor?.story === place.story) view.select(anchor, place);
  }

  function click(event: MouseEvent) {
    if (!view) return;
    const isTouch = (event as PointerEvent).pointerType === 'touch';
    if (!isTouch && event.detail < 2) return;
    const place = view.placeAt(event.clientX, event.clientY);
    if (place && event.detail > 1) view.selectAround(place, Math.min(3, event.detail));
    else if (place) view.select(place);
    view.focus();
  }

  /** Opens a link: only one that leads to a page or to a letter. */
  function follow({ clientX, clientY }: MouseEvent) {
    const place = view?.placeAt(clientX, clientY);
    const href = place && word.edits.linkUnder(place);
    if (href && /^(https?|mailto):/i.test(href)) window.open(href, '_blank', 'noopener,noreferrer');
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions (the text box has the keys) -->
<div
  class="pages"
  {@attach pages}
  onscroll={() => view?.redraw()}
  onpointerdown={pointerdown}
  onpointermove={pointermove}
  onpointerup={() => (dragged = false)}
  onpointercancel={() => (dragged = false)}
  onclick={click}
>
  {#if view}
    {@const shown = view}
    <div class="stack" {@attach placed({ x: 0, y: 0, ...shown.size })}>
      {#each shown.papers as paper (paper.id)}
        <div
          class="paper"
          aria-hidden="true"
          {@attach placed(paper)}
          {@attach (host) => shown.hold(paper, host)}
        ></div>
      {/each}
      <div class="marks" aria-hidden="true">
        {#each shown.others as { person, name, caret, picked } (person)}
          <div class="person person-{person % PERSON_COLOURS}">
            {#each picked as part, index (index)}<i class="picked" {@attach placed(part)}
              ></i>{/each}
            {#if caret}
              <b class="caret" class:top={caret.y < 40} {@attach placed(caret)}>
                <span>{name}</span>
              </b>
            {/if}
          </div>
        {/each}
        {#each shown.picked as part, index (index)}
          <i class="own" {@attach placed(part)}></i>
        {/each}
        {#if shown.caret && focused && shown.picked.length === 0}
          {#key `${shown.caret.x} ${shown.caret.y}`}
            <b class="own-caret" {@attach placed(shown.caret)}></b>
          {/key}
        {/if}
      </div>
      <textarea
        class="keys"
        aria-label="Text of {name}"
        autocapitalize="sentences"
        spellcheck="false"
        rows="1"
        readonly={!shown.editable}
        {@attach typing}
        {@attach (element) => {
          const { x, y, height } = shown.caret ?? { x: 0, y: 0, height: 20 };
          at(element, { x, y, height, width: 1 });
        }}
        onfocus={() => (focused = true)}
        onblur={() => (focused = false)}></textarea>
    </div>
  {/if}
</div>

<style>
  /* Out of the flow: the pages must not make the window around them larger. */
  .pages {
    position: absolute;
    inset: 0;
    overflow: auto;
    background: var(--bg-sunken);
    cursor: text;
    touch-action: pan-x pan-y;
  }

  .stack {
    position: relative;
  }

  .paper,
  .marks,
  .marks i,
  .marks b,
  .keys {
    position: absolute;
    left: 0;
    top: 0;
  }

  /* Paper is white in the dark theme too: the colours of a document are made for it. */
  .paper {
    background: #fff;
    box-shadow: var(--shadow-raised);
    overflow: hidden;
  }

  .paper :global(canvas) {
    display: block;
  }

  .marks {
    pointer-events: none;
    color-scheme: light;
  }

  .own {
    background: color-mix(in srgb, var(--action) 28%, transparent);
  }

  .own-caret {
    background: #16181b;
    animation: blink 1.1s steps(1) infinite;
  }

  @keyframes blink {
    50% {
      opacity: 0;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .own-caret {
      animation: none;
    }
  }

  .person .picked {
    background: color-mix(in srgb, var(--person) 28%, transparent);
  }

  .person .caret {
    background: var(--person);
  }

  .caret span {
    position: absolute;
    left: 0;
    bottom: 100%;
    padding: 0 5px;
    border-radius: 4px 4px 4px 0;
    background: var(--person);
    color: var(--on-action);
    font: 600 11px/16px var(--font-ui);
    white-space: nowrap;
  }

  .caret.top span {
    top: 100%;
    bottom: auto;
    border-radius: 0 4px 4px 4px;
  }

  .person-0 {
    --person: var(--action);
  }
  .person-1 {
    --person: var(--success);
  }
  .person-2 {
    --person: var(--warning);
  }
  .person-3 {
    --person: var(--danger);
  }
  .person-4 {
    --person: var(--text-secondary);
  }
  .person-5 {
    --person: var(--action-active);
  }

  /* 16 px: a phone zooms the page into a box with smaller text. */
  .keys {
    padding: 0;
    border: 0;
    outline: 0;
    background: transparent;
    font-size: 16px;
    opacity: 0;
    overflow: hidden;
    pointer-events: none;
    resize: none;
    white-space: pre;
  }
</style>
