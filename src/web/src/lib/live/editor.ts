import { closeBrackets, closeBracketsKeymap } from '@codemirror/autocomplete';
import { defaultKeymap, indentWithTab } from '@codemirror/commands';
import { bracketMatching, indentOnInput } from '@codemirror/language';
import { highlightSelectionMatches, search, searchKeymap } from '@codemirror/search';
import { Compartment, EditorState } from '@codemirror/state';
import {
  drawSelection,
  EditorView,
  highlightActiveLine,
  highlightActiveLineGutter,
  keymap,
  lineNumbers,
} from '@codemirror/view';
import { yCollab, yUndoManagerKeymap } from 'y-codemirror.next';
import type * as Y from 'yjs';
import { othersCursors, ownCursor, showPeople } from './cursors';
import { languageOf } from './languages';
import type { LivePerson } from './connection.svelte';
import { theme } from './theme';

/** The search panel's words as the rest of the app writes its buttons. */
const PHRASES = {
  next: 'Next',
  previous: 'Previous',
  all: 'All',
  'match case': 'Match case',
  regexp: 'Pattern',
  'by word': 'Whole words',
  replace: 'Replace',
  'replace all': 'Replace all',
};

export interface EditorOptions {
  text: Y.Text;
  /** The file's name: it decides the colours and names the text box. */
  name: string;
  moveCursor: (cursor: Uint8Array) => void;
}

/**
 * The editor of one shared text inside `host`. It lives in a shadow root because CodeMirror then adds its styles as
 * constructed sheets, which `style-src 'self'` allows; in the page it would add a style element, which it forbids.
 */
export class TextView {
  private readonly view: EditorView;
  private readonly access = new Compartment();
  private readonly language = new Compartment();

  constructor(host: HTMLElement, { text, name, moveCursor }: EditorOptions) {
    const root = host.shadowRoot ?? host.attachShadow({ mode: 'open', delegatesFocus: true });
    // The dialog's Tab order sees the host only; focus on it goes on to the text.
    host.tabIndex = 0;
    this.view = new EditorView({
      parent: root,
      root,
      state: EditorState.create({
        doc: text.toString(),
        extensions: [
          lineNumbers(),
          highlightActiveLine(),
          highlightActiveLineGutter(),
          drawSelection(),
          EditorState.allowMultipleSelections.of(true),
          EditorView.lineWrapping,
          EditorView.contentAttributes.of({
            'aria-label': `Text of ${name}`,
            'aria-description': 'Tab indents. After Control+M, Tab moves on.',
          }),
          bracketMatching(),
          closeBrackets(),
          indentOnInput(),
          search({ top: true }),
          EditorState.phrases.of(PHRASES),
          highlightSelectionMatches(),
          keymap.of([
            ...closeBracketsKeymap,
            ...yUndoManagerKeymap,
            ...searchKeymap,
            ...defaultKeymap,
            indentWithTab,
          ]),
          // Its undo knows only what was typed here.
          yCollab(text, null),
          othersCursors(text),
          ownCursor(text, moveCursor),
          this.language.of([]),
          this.access.of(readOnly(true)),
          theme,
        ],
      }),
    });
    void this.colour(name);
  }

  private async colour(name: string) {
    try {
      const language = await languageOf(name);
      if (language) this.view.dispatch({ effects: this.language.reconfigure(language) });
    } catch (cause) {
      // The text is as good without colours.
      console.warn('The colours of this file type were not loaded', cause);
    }
  }

  setEditable(editable: boolean) {
    this.view.dispatch({ effects: this.access.reconfigure(readOnly(!editable)) });
  }

  showPeople(people: ReadonlyMap<number, LivePerson>) {
    showPeople(this.view, people);
  }

  focus() {
    this.view.focus();
  }

  destroy() {
    this.view.destroy();
  }
}

/** Focus, selection and copying go on in a text that may only be read. */
const readOnly = (yes: boolean) => EditorState.readOnly.of(yes);
