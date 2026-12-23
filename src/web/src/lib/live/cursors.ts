import { StateEffect, StateField, type Extension, type Range } from '@codemirror/state';
import {
  Decoration,
  EditorView,
  ViewPlugin,
  WidgetType,
  type DecorationSet,
} from '@codemirror/view';
import * as Y from 'yjs';
import type { LivePerson } from './connection.svelte';

/** Colours to tell people apart by, `--person-0` and up of the editor's theme. */
export const PERSON_COLOURS = 6;

/** Both ends of a selection as places in the shared text, so that they move with everyone's edits. */
export function encodeSelection(text: Y.Text, anchor: number, head: number): Uint8Array {
  const [from, to] = [anchor, head].map((at) =>
    Y.encodeRelativePosition(Y.createRelativePositionFromTypeIndex(text, at)),
  ) as [Uint8Array, Uint8Array];
  return Uint8Array.from([from.length, ...from, ...to]);
}

/** Null for a place that is not in this copy (yet), and for bytes that are no selection. */
export function decodeSelection(
  text: Y.Text,
  bytes: Uint8Array,
): { anchor: number; head: number } | null {
  const { doc } = text;
  const split = 1 + (bytes[0] ?? 0);
  if (!doc || bytes.length <= split) return null;
  try {
    const [anchor, head] = [bytes.subarray(1, split), bytes.subarray(split)].map((part) =>
      Y.createAbsolutePositionFromRelativePosition(Y.decodeRelativePosition(part), doc),
    );
    return anchor && head ? { anchor: anchor.index, head: head.index } : null;
  } catch (cause) {
    // Another person's page sent it: nothing to show, and no reason to stop editing.
    console.warn('Ignoring a cursor that cannot be read', cause);
    return null;
  }
}

class Caret extends WidgetType {
  constructor(
    private readonly name: string,
    private readonly colour: number,
  ) {
    super();
  }

  override eq(other: Caret) {
    return other.name === this.name && other.colour === this.colour;
  }

  toDOM() {
    const caret = document.createElement('span');
    caret.className = `cm-person cm-person-${this.colour}`;
    caret.setAttribute('aria-hidden', 'true');
    const label = document.createElement('span');
    label.className = 'cm-person-name';
    label.textContent = this.name;
    // A joiner on each side keeps the line as high as it is without the caret.
    caret.append('\u2060', label, '\u2060');
    return caret;
  }

  override ignoreEvent() {
    return true;
  }
}

const show = StateEffect.define<ReadonlyMap<number, LivePerson>>();

/** Draws the others' cursors and selections with classes only: the CSP allows no style attribute. */
export function othersCursors(text: Y.Text): Extension {
  const field = StateField.define<DecorationSet>({
    create: () => Decoration.none,
    update(shown, transaction) {
      let next = shown.map(transaction.changes);
      for (const effect of transaction.effects) {
        if (effect.is(show)) next = draw(text, effect.value, transaction.newDoc.length);
      }
      return next;
    },
    provide: (of) => EditorView.decorations.from(of),
  });
  return field;
}

function draw(text: Y.Text, people: ReadonlyMap<number, LivePerson>, length: number) {
  const marks: Range<Decoration>[] = [];
  for (const [person, { name, cursor }] of people) {
    const at = cursor && decodeSelection(text, cursor);
    if (!at) continue;
    const colour = person % PERSON_COLOURS;
    const [from, to] = [Math.min(at.anchor, at.head), Math.max(at.anchor, at.head)];
    if (to > length) continue;
    if (from < to) {
      marks.push(Decoration.mark({ class: `cm-picked cm-picked-${colour}` }).range(from, to));
    }
    marks.push(Decoration.widget({ widget: new Caret(name, colour), side: 1 }).range(at.head));
  }
  return Decoration.set(marks, true);
}

export const showPeople = (view: EditorView, people: ReadonlyMap<number, LivePerson>) =>
  view.dispatch({ effects: show.of(people) });

/** Tells the room where this person's cursor is, when it has moved. */
export const ownCursor = (text: Y.Text, moved: (cursor: Uint8Array) => void): Extension =>
  ViewPlugin.define(() => ({
    update({ selectionSet, focusChanged, state }) {
      if (!selectionSet && !focusChanged) return;
      const { anchor, head } = state.selection.main;
      moved(encodeSelection(text, anchor, head));
    },
  }));
