import {
  createYrsInputPositionMap,
  createYrsPositionProjection,
  createYrsSession,
  displayPositionToYrsLoc,
  type YrsLoc,
  type YrsPositionProjection,
  type YrsSelection,
  type YrsSession,
} from '@betteroffice/docx/yrs';
import type { Document } from '@betteroffice/docx/types/document';
import { Edits, textOf } from './edits';
import { PageLayout } from './layout';
import { samePlace } from './places';

/** The part of a document that is edited here. Headers, footers and notes are shown. */
const BODY = 'body';

/** One Word document on the page: the engine with everybody's edits in it, and its pages. */
export class WordDocument {
  readonly edits: Edits;
  /** The paragraph styles to choose from, as the file names them. */
  readonly styles: { id: string; name: string }[];
  /** For whoever shows it: something is different now. */
  onchange: () => void = () => undefined;
  private projection: YrsPositionProjection | null = null;

  private constructor(
    readonly session: YrsSession,
    private readonly file: Uint8Array,
    model: Document,
    readonly layout: PageLayout,
    edited: (update: Uint8Array) => void,
  ) {
    this.edits = new Edits(session, model);
    this.styles = (model.package.styles?.styles ?? [])
      .filter((style) => style.type === 'paragraph' && !style.hidden && !style.semiHidden)
      .filter(
        (style) => style.default || style.qFormat || /^heading [1-6]$/i.test(style.name ?? ''),
      )
      .map(({ styleId, name = styleId }) => ({
        id: styleId,
        name: name.charAt(0).toUpperCase() + name.slice(1),
      }));
    session.beginUndoCapture();
    session.onUpdate((update, origin) => {
      if (origin === 'local') edited(update);
      this.projection = null;
      this.onchange();
    });
  }

  /** The file, and in place of its text a state with everybody's edits. */
  static async open(
    file: Uint8Array,
    states: Uint8Array[],
    edited: (update: Uint8Array) => void,
  ): Promise<WordDocument> {
    const session = await createYrsSession();
    try {
      session.openDocx(file, false);
      const model = session.materializeDocx();
      if (!model) throw new Error('the engine has no document');
      const [state, ...since] = states;
      if (state) session.loadState(state);
      for (const update of since) session.applyUpdate(update);
      const layout = await PageLayout.of(session, model);
      const document = new WordDocument(session, file, model, layout, edited);
      const first = session.paragraphSpans(BODY)[0];
      if (first) document.edits.select({ story: BODY, paraId: first.paraId, offset: 0 });
      return document;
    } catch (cause) {
      session.destroy();
      throw cause;
    }
  }

  /** An edit of somebody else, or a state with many. What is in it already does no harm. */
  take(update: Uint8Array) {
    this.session.applyUpdate(update);
  }

  text(): string {
    const all = this.session.paragraphSpans(BODY);
    const [first, last] = [all[0], all.at(-1)];
    if (!first || !last) return '';
    return textOf(this.session, {
      story: BODY,
      start: { paraId: first.paraId, offset: 0 },
      end: { paraId: last.paraId, offset: last.length },
    });
  }

  /** The file with every edit, checked like the one the server saves. */
  async toFile(): Promise<Blob> {
    const { save } = await import('$word-file');
    return new Blob([
      (await save(this.file, this.session.encodeState())) as Uint8Array<ArrayBuffer>,
    ]);
  }

  get selection(): YrsSelection | null {
    return this.session.selection();
  }

  /** A place in the text as the number that the pages know it by. */
  positionOf(at: YrsLoc): number | null {
    return this.places()?.positionForLoc(at) ?? null;
  }

  placeAt(position: number): YrsLoc | null {
    const target = this.places()?.targetAt(position);
    if (!target) return null;
    const spans = this.session.paragraphSpans(target.story);
    return displayPositionToYrsLoc(
      createYrsInputPositionMap(target.story, spans),
      target.displayPosition,
    );
  }

  /** The nearest place before or after one, in reading order: also into a cell of a table and out of it. */
  beside(at: YrsLoc, way: -1 | 1): YrsLoc | null {
    const from = this.positionOf(at);
    const end = this.places()?.size ?? 0;
    if (from === null) return null;
    for (let position = from + way; position >= 0 && position <= end; position += way) {
      const place = this.placeAt(position);
      // Between two paragraphs or cells there are numbers without a place of their own.
      if (place && !samePlace(place, at) && this.positionOf(place) === position) return place;
    }
    return null;
  }

  destroy() {
    this.onchange = () => undefined;
    this.layout.destroy();
    this.session.destroy();
  }

  private places(): YrsPositionProjection | null {
    this.projection ??= createYrsPositionProjection(this.session, BODY);
    return this.projection;
  }
}
