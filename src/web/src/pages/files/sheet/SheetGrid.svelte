<script lang="ts">
  import { untrack } from 'svelte';
  import type { Attachment } from 'svelte/attachments';
  import { rectOf, type Desk } from '$lib/live/sheet';
  import type { MenuPlace } from '../browse';
  import { letterOf } from '../keys';
  import { SheetView, SIDE, TOP } from './view.svelte';

  /** The cells on their canvas, and the box where typing goes. */
  let { desk, label, onmenu }: { desk: Desk; label: string; onmenu: (place: MenuPlace) => void } =
    $props();

  let view = $state.raw<SheetView | null>(null);
  let box: HTMLTextAreaElement | undefined = $state();
  let scroller: HTMLElement | undefined = $state();
  let cursor = $state('cursor-cell');
  const typing = $derived(desk.draft?.where === 'cell');
  /** Where the active cell is seen, for the box over it. */
  const place = $derived.by(() => {
    const { active, area, look } = desk;
    if (!view?.grid) return null;
    const whole = look?.merged ? area : { ...active, toRow: active.row, toCol: active.col };
    return rectOf(view.grid, whole);
  });
  const said = $derived(
    desk.look ? `${label}: ${desk.look.input === '' ? 'empty' : desk.look.input}` : label,
  );

  export const focus = () => box?.focus({ preventScroll: true });

  const sheet: Attachment<HTMLCanvasElement> = (canvas) => {
    if (!scroller) return;
    const host = scroller;
    const made = untrack(() => new SheetView(desk, host, canvas));
    view = made;
    desk.onchange = () => made.refresh();
    desk.onmove = () => {
      const { row, col } = desk.moving;
      void made.reveal(row, col);
    };
    untrack(() => {
      made.refresh();
      focus();
    });
    $effect(() => {
      // All that is drawn over the cells.
      void [desk.area, desk.active, desk.look, made.guide];
      for (const person of desk.live.people.values()) void person.cursor;
      made.repaint();
    });
    return () => {
      made.close();
      view = null;
    };
  };

  /** The box covers its cell, and grows with what is typed. */
  const cover: Attachment<HTMLTextAreaElement> = (element) => {
    const { style } = element;
    void desk.draft?.text;
    const at = place;
    style.left = `${at ? at.x + SIDE : 0}px`;
    style.top = `${at ? at.y + TOP : -100}px`;
    style.width = `${Math.max(at?.w ?? 0, 40) + 1}px`;
    style.height = `${(at?.h ?? 20) + 1}px`;
    if (!typing) return;
    const room = (element.parentElement?.clientWidth ?? 0) - (at ? at.x + SIDE : 0) - 16;
    style.width = `${Math.min(Math.max(at?.w ?? 0, element.scrollWidth + 4), Math.max(room, 80))}px`;
    style.height = `${Math.max(at?.h ?? 0, element.scrollHeight)}px`;
  };

  // The mouse

  type Drag =
    | { kind: 'cells' }
    | { kind: 'rows' | 'cols'; from: number }
    | { kind: 'size'; axis: 'rows' | 'cols'; line: number; start: number };
  let drag: Drag | null = null;
  let last = { x: 0, y: 0 };
  let rolling = 0;

  function pointOf(event: MouseEvent) {
    const box = scroller?.getBoundingClientRect();
    return { x: event.clientX - (box?.left ?? 0), y: event.clientY - (box?.top ?? 0) };
  }

  /** On the scroll bars, which are the scroller's own. */
  const outside = ({ x, y }: { x: number; y: number }) =>
    !scroller || x >= scroller.clientWidth || y >= scroller.clientHeight;

  function pointerdown(event: PointerEvent) {
    const point = pointOf(event);
    const at = view?.at(point.x, point.y);
    if (!at || outside(point)) return;
    // A finger scrolls; its tap selects (below).
    if (event.pointerType === 'touch') return;
    event.preventDefault();
    if (event.button === 2 && inSelection(at.row, at.col, at.bar)) return focus();
    if (desk.draft) void desk.commit();
    focus();
    last = point;
    if (at.edge && event.button === 0) {
      drag = { kind: 'size', axis: at.edge.axis, line: at.edge.line, start: at.edge.start };
    } else if (at.bar === 'corner') desk.selectAll();
    else if (at.bar) {
      const line = at.bar === 'rows' ? at.row : at.col;
      drag = { kind: at.bar, from: line };
      desk.selectLines(at.bar, line, line);
    } else {
      drag = { kind: 'cells' };
      if (event.shiftKey) desk.extendTo(at.row, at.col);
      else desk.select(at.row, at.col);
    }
    if (event.button !== 0) drag = null;
    if (drag) scroller?.setPointerCapture(event.pointerId);
  }

  function pointermove(event: PointerEvent) {
    last = pointOf(event);
    if (!drag) {
      const at = view?.at(last.x, last.y);
      cursor = at?.edge
        ? at.edge.axis === 'cols'
          ? 'cursor-col-resize'
          : 'cursor-row-resize'
        : at?.bar
          ? 'cursor-default'
          : 'cursor-cell';
      return;
    }
    dragTo();
    if (drag.kind !== 'size' && rolling === 0) rolling = requestAnimationFrame(roll);
  }

  function dragTo() {
    const at = view?.at(Math.max(last.x, SIDE), Math.max(last.y, TOP));
    if (!drag || !view || !at) return;
    if (drag.kind === 'cells') desk.extendTo(at.row, at.col);
    else if (drag.kind === 'size') {
      const to = drag.axis === 'cols' ? last.x - SIDE : last.y - TOP;
      view.guide = { axis: drag.axis, at: Math.max(to, drag.start + 8) };
    } else desk.selectLines(drag.kind, drag.from, drag.kind === 'rows' ? at.row : at.col);
  }

  /** While the pointer is held past an edge, the sheet moves on. */
  function roll() {
    rolling = 0;
    if (!drag || drag.kind === 'size' || !scroller) return;
    const past = (at: number, from: number, to: number) =>
      at < from ? at - from : at > to ? at - to : 0;
    const across = drag.kind === 'rows' ? 0 : past(last.x, SIDE, scroller.clientWidth);
    const down = drag.kind === 'cols' ? 0 : past(last.y, TOP, scroller.clientHeight);
    if (across === 0 && down === 0) return;
    scroller.scrollBy(across / 3, down / 3);
    dragTo();
    rolling = requestAnimationFrame(roll);
  }

  function pointerup() {
    if (drag?.kind === 'size' && view?.guide) {
      desk.resize(drag.axis, drag.line, Math.round(view.guide.at - drag.start));
      view.guide = null;
    }
    drag = null;
  }

  /** A tap of a finger. */
  function click(event: MouseEvent) {
    if (!(event instanceof PointerEvent) || event.pointerType !== 'touch') return;
    const point = pointOf(event);
    const at = view?.at(point.x, point.y);
    if (!at || outside(point)) return;
    if (desk.draft) void desk.commit();
    if (at.bar === 'corner') desk.selectAll();
    else if (at.bar) {
      const line = at.bar === 'rows' ? at.row : at.col;
      desk.selectLines(at.bar, line, line);
    } else desk.select(at.row, at.col);
    focus();
  }

  function inSelection(row: number, col: number, bar: string | null) {
    const { area } = desk;
    if (bar === 'corner') return false;
    const down = bar === 'cols' || (row >= area.row && row <= area.toRow);
    const across = bar === 'rows' || (col >= area.col && col <= area.toCol);
    const whole =
      bar === 'cols'
        ? area.toRow - area.row > 100_000
        : bar !== 'rows' || area.toCol - area.col > 16_000;
    return down && across && whole;
  }

  function doubleclick(event: MouseEvent) {
    const point = pointOf(event);
    const at = view?.at(point.x, point.y);
    if (at && at.bar === null && !outside(point)) void desk.startDraft('cell');
  }

  function contextmenu(event: MouseEvent) {
    event.preventDefault();
    if (desk.mayEdit) onmenu({ x: event.clientX, y: event.clientY });
  }

  // The keyboard

  const ARROWS = {
    ArrowUp: 'Up',
    ArrowDown: 'Down',
    ArrowLeft: 'Left',
    ArrowRight: 'Right',
  } as const;
  /** The draft began with typing over the cell, so an arrow ends it as in other programs. */
  let over = false;

  function keydown(event: KeyboardEvent) {
    // Letters are still being put together (Japanese, accents).
    if (event.isComposing) return;
    const control = event.ctrlKey || event.metaKey;
    const done = () => event.preventDefault();
    const { key, shiftKey } = event;
    const arrow = ARROWS[key as keyof typeof ARROWS] as
      (typeof ARROWS)[keyof typeof ARROWS] | undefined;

    if (key === 'Enter' && !event.altKey && !control) {
      done();
      if (!desk.draft && !shiftKey && desk.mayEdit) {
        over = false;
        void desk.startDraft('cell');
        return;
      }
      void desk.commit();
      void desk.step(shiftKey ? 'Up' : 'Down');
    } else if (key === 'Enter' && typing) {
      done();
      insertLine();
    } else if (key === 'Tab') {
      done();
      void desk.commit();
      void desk.step(shiftKey ? 'Left' : 'Right');
    } else if (key === 'Escape') {
      done();
      if (desk.draft) desk.dropDraft();
      // Tab stays in the cells, so this is the way out for the keyboard.
      else box?.closest('[role="dialog"]')?.querySelector<HTMLElement>('[data-autofocus]')?.focus();
    } else if (typing) {
      if (!arrow || !over || shiftKey) return;
      done();
      void desk.commit();
      void desk.step(arrow);
    } else if (arrow) {
      done();
      void desk.step(arrow, { far: control, extend: shiftKey });
    } else if (key === 'F2') {
      done();
      over = false;
      void desk.startDraft('cell');
    } else if (key === 'Delete' || key === 'Backspace') {
      done();
      desk.clear();
    } else if (key === 'PageUp' || key === 'PageDown') {
      done();
      const rows = Math.max(1, (view?.grid?.rowOffsets.length ?? 20) - 3);
      const { row, col } = shiftKey ? desk.moving : desk.active;
      const to = Math.min(Math.max(row + (key === 'PageUp' ? -rows : rows), 0), 1_048_575);
      if (shiftKey) desk.extendTo(to, col);
      else desk.select(to, col);
      desk.onmove();
    } else if (key === 'Home') {
      done();
      const row = control ? 0 : desk.moving.row;
      if (shiftKey) desk.extendTo(row, 0);
      else desk.select(row, 0);
      desk.onmove();
    } else if (control) shortcut(event);
  }

  function shortcut(event: KeyboardEvent) {
    const key = letterOf(event);
    const { live, look, mayEdit } = desk;
    if (key === 'z' && !event.shiftKey) live.undo();
    else if (key === 'y' || key === 'z') live.redo();
    else if (key === 'a') desk.selectAll();
    else if (key === 'b' && mayEdit) desk.style({ bold: !look?.formatting?.bold });
    else if (key === 'i' && mayEdit) desk.style({ italic: !look?.formatting?.italic });
    else return;
    event.preventDefault();
  }

  function insertLine() {
    if (!box) return;
    box.setRangeText('\n', box.selectionStart, box.selectionEnd, 'end');
    desk.type(box.value);
  }

  function input() {
    if (!box) return;
    if (typing) desk.type(box.value);
    else if (box.value !== '') {
      over = true;
      void desk.startDraft('cell', box.value);
      // A cell that must not be changed takes no letters.
      if (!desk.draft) box.value = '';
    }
  }

  async function putText(text: Promise<string>) {
    // Browsers give a page without HTTPS no clipboard.
    if (!navigator.clipboard) throw new Error(`No clipboard for ${(await text).length} letters.`);
    const plain = text.then((shown) => new Blob([shown], { type: 'text/plain' }));
    await Promise.all([
      plain,
      navigator.clipboard.write([new ClipboardItem({ 'text/plain': plain })]),
    ]);
  }

  /** Copying needs the engine's answer, which the clipboard waits for. */
  function copy(event: ClipboardEvent, cut: boolean) {
    if (typing) return;
    event.preventDefault();
    const text = desk.copy(cut);
    putText(text)
      .then(() => desk.empty())
      .catch((cause: unknown) => {
        console.warn('The cells could not be copied.', cause);
        desk.live.problem = { why: 'notCopied' };
      });
  }

  function paste(event: ClipboardEvent) {
    if (typing) return;
    event.preventDefault();
    void desk.paste(event.clipboardData?.getData('text/plain') ?? '');
  }

  // The text of the box: the draft, and nothing between drafts.
  $effect(() => {
    if (!box) return;
    const text = typing ? (desk.draft?.text ?? '') : '';
    if (box.value !== text) {
      box.value = text;
      box.setSelectionRange(text.length, text.length);
    }
  });
</script>

<div class="relative min-h-0 w-full flex-1 overflow-hidden rounded-card border border-line">
  <!-- The box beside it has the keyboard; here is only the pointer. -->
  <div
    bind:this={scroller}
    class="absolute inset-0 overflow-auto overscroll-contain {cursor}"
    role="presentation"
    onscroll={() => view?.refresh()}
    onpointerdown={pointerdown}
    onpointermove={pointermove}
    onpointerup={pointerup}
    onpointercancel={pointerup}
    onclick={click}
    ondblclick={doubleclick}
    oncontextmenu={contextmenu}
  >
    <div
      {@attach (spacer) => {
        spacer.style.width = `${(view?.extent.width ?? 0) + SIDE}px`;
        spacer.style.height = `${(view?.extent.height ?? 0) + TOP}px`;
      }}
    >
      {#if scroller}
        <canvas class="sticky top-0 left-0 block" aria-hidden="true" {@attach sheet}></canvas>
      {/if}
    </div>
  </div>
  <textarea
    bind:this={box}
    class="absolute resize-none overflow-hidden border-2 border-action bg-raised px-1 text-small whitespace-pre text-ink outline-none {typing
      ? ''
      : 'pointer-events-none opacity-0'}"
    aria-label={said}
    autocomplete="off"
    autocapitalize="off"
    spellcheck="false"
    onkeydown={keydown}
    oninput={input}
    oncopy={(event) => copy(event, false)}
    oncut={(event) => copy(event, true)}
    onpaste={paste}
    {@attach cover}></textarea>
</div>
