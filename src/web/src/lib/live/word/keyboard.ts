import { lineOf, rangeOf, startOf } from './places';
import type { Move, WordView } from './view.svelte';

/** Before the line in the text box: a phone tells of Backspace only when there is something to delete. */
const BEFORE = '\u200B';

const KEYS: Record<string, Move> = {
  ArrowLeft: 'left',
  ArrowRight: 'right',
  ArrowUp: 'up',
  ArrowDown: 'down',
  PageUp: 'pageUp',
  PageDown: 'pageDown',
  Home: 'lineStart',
  End: 'lineEnd',
};
const WITH_CTRL: Record<string, Move> = {
  ArrowLeft: 'wordLeft',
  ArrowRight: 'wordRight',
  Home: 'start',
  End: 'end',
};

const isMac = /Mac|iP(hone|ad|od)/.test(navigator.platform);

/**
 * Typing. The browser types into a text box that nobody sees, which holds the paragraph of the cursor: so a keyboard of
 * a phone knows the words around it, and a screen reader reads them. The document is what counts: the box is filled
 * from it after every change.
 */
export class Keyboard {
  private composing = false;
  /** Tab goes to the next control and not into the text. */
  private leaving = false;
  /** What the box was given, and the paragraph of it; null when several are selected. */
  private given: { value: string; paraId: string | null; story: string } | null = null;

  constructor(
    private readonly box: HTMLTextAreaElement,
    private readonly view: WordView,
  ) {
    const on = <Name extends keyof HTMLElementEventMap>(
      name: Name,
      listener: (event: HTMLElementEventMap[Name]) => void,
    ) => box.addEventListener(name, listener);
    on('keydown', (event) => this.keydown(event));
    on('beforeinput', (event) => this.beforeInput(event));
    on('input', () => {
      if (!this.composing) this.absorb();
    });
    on('compositionstart', () => (this.composing = true));
    on('compositionend', () => {
      this.composing = false;
      this.absorb();
    });
    on('copy', (event) => this.copy(event));
    on('cut', (event) => {
      this.copy(event);
      this.view.edit((edits) => edits.range() && edits.insert(''));
    });
    on('paste', (event) => {
      event.preventDefault();
      const text = event.clipboardData?.getData('text/plain') ?? '';
      if (text !== '') this.view.edit((edits) => edits.insert(text));
    });
    on('blur', () => (this.leaving = false));
  }

  /** Fills the box from the document. */
  sync() {
    if (this.composing) return;
    const { word } = this.view;
    const { selection } = word;
    if (!selection) return;
    const range = rangeOf(word.session, selection.anchor, selection.head);
    const isOne = range.start.paraId === range.end.paraId;
    const value = BEFORE + (isOne ? lineOf(word.session, startOf(range)) : '');
    this.given = { value, paraId: isOne ? range.start.paraId : null, story: range.story };
    if (this.box.value !== value) this.box.value = value;
    const [from, to] = isOne ? [1 + range.start.offset, 1 + range.end.offset] : [1, 1];
    if (this.box.selectionStart !== from || this.box.selectionEnd !== to) {
      this.box.setSelectionRange(from, to);
    }
  }

  private keydown(event: KeyboardEvent) {
    if (event.isComposing) return;
    const { view } = this;
    const ctrl = isMac ? event.metaKey : event.ctrlKey;
    const { key, shiftKey } = event;
    const done = () => {
      event.preventDefault();
    };
    if (ctrl && !event.altKey) {
      switch (key.toLowerCase()) {
        case 'a':
          view.selectAll();
          return done();
        case 'b':
          view.edit((edits) => edits.toggle('bold'));
          return done();
        case 'i':
          view.edit((edits) => edits.toggle('italic'));
          return done();
        case 'u':
          view.edit((edits) => edits.toggle('underline'));
          return done();
        case 'z':
          view.edit((edits) => (shiftKey ? edits.redo() : edits.undo()));
          return done();
        case 'y':
          view.edit((edits) => edits.redo());
          return done();
        case 'm':
          this.leaving = !this.leaving;
          return done();
      }
    }
    const move = (ctrl || event.altKey ? WITH_CTRL[key] : undefined) ?? KEYS[key];
    if (move) {
      view.move(move, shiftKey);
      return done();
    }
    if (key === 'Tab' && !this.leaving && !shiftKey && !ctrl && view.editable) {
      view.edit((edits) => edits.insert('\t'));
      return done();
    }
    if (key === 'Enter' && !ctrl) {
      view.edit((edits) => (shiftKey ? edits.newLine() : edits.newParagraph()));
      return done();
    }
    if (key === 'Backspace' || key === 'Delete') {
      const by = event.ctrlKey || event.altKey ? 'word' : 'character';
      view.edit((edits) => edits.remove(key === 'Delete' ? 1 : -1, by));
      return done();
    }
  }

  private beforeInput(event: InputEvent) {
    // Of these the result is read when they are over: they may change what stands there already.
    if (event.isComposing || event.inputType === 'insertCompositionText') return;
    if (event.inputType === 'insertReplacementText') return;
    event.preventDefault();
    this.view.edit((edits) => {
      switch (event.inputType) {
        case 'insertText':
          return edits.insert(event.data ?? '');
        case 'insertParagraph':
        case 'insertLineBreak':
          // Enter of a keyboard without keys; `keydown` takes the others.
          return edits.newParagraph();
        case 'deleteContentBackward':
          return edits.remove(-1, 'character');
        case 'deleteContentForward':
          return edits.remove(1, 'character');
        case 'deleteWordBackward':
          return edits.remove(-1, 'word');
        case 'deleteWordForward':
          return edits.remove(1, 'word');
        case 'historyUndo':
          return edits.undo();
        case 'historyRedo':
          return edits.redo();
      }
    });
  }

  /** Takes what the browser did in the box into the document. */
  private absorb() {
    const { given, box, view } = this;
    if (!given || box.value === given.value) return;
    const { value } = box;
    if (!value.startsWith(BEFORE) && given.value.endsWith(value)) {
      view.edit((edits) => edits.remove(-1, 'character'));
      return this.refill();
    }
    let from = 0;
    while (from < given.value.length && given.value[from] === value[from]) from += 1;
    let tail = 0;
    const most = Math.min(given.value.length, value.length) - from;
    while (tail < most && given.value.at(-1 - tail) === value.at(-1 - tail)) tail += 1;
    const text = value.slice(from, value.length - tail).replaceAll(BEFORE, '');
    const { story, paraId } = given;
    const { session } = view.word;
    const at = paraId === null ? null : { story, paraId, offset: 0 };
    view.edit((edits) => {
      // Somebody else changed the paragraph meanwhile: the cursor has moved with it.
      if (!at || BEFORE + lineOf(session, at) !== given.value) return edits.insert(text);
      const to = given.value.length - tail;
      edits.replace(at, Math.max(0, from - 1), Math.max(0, to - 1), text);
    });
    this.refill();
  }

  private refill() {
    // Also when the document did not take it.
    this.given = null;
    this.sync();
  }

  private copy(event: ClipboardEvent) {
    event.preventDefault();
    const text = this.view.word.edits.text();
    if (text !== '') event.clipboardData?.setData('text/plain', text);
  }
}
