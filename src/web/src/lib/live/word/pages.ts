import {
  createCanvasImageResolver,
  displayPageIsShiftOf,
  displayPageRevision,
  GlyphCache,
  rasterizeDisplayPageToBackBuffer,
  type DisplayPage,
} from '@betteroffice/docx/layout/render';
import type { YrsSession } from '@betteroffice/docx/yrs';

/** Paints pages on canvases, and a page again only when it looks different. */
export class Painter {
  private readonly tools;

  constructor(session: YrsSession) {
    this.tools = {
      // Only pictures that are in the file: nothing is fetched because of what a document says.
      resolveImage: createCanvasImageResolver({
        media: (token) => session.mediaSource(token),
        mediaScope: () => session.mediaScope(),
      }),
      glyphCache: new GlyphCache({
        provider: (font, glyph, bold) => session.outlineGlyphJson(font, glyph, bold),
      }),
    };
  }

  async paint(page: DisplayPage, scale: number): Promise<HTMLCanvasElement> {
    const canvas = document.createElement('canvas');
    await rasterizeDisplayPageToBackBuffer(canvas, page, this.tools, devicePixelRatio, scale);
    return canvas;
  }
}

/** One page on the screen: a canvas that always gets the newest picture in the end. */
export class Sheet {
  private shown: { page: DisplayPage; revision: number; scale: number; ratio: number } | null =
    null;
  private wanted: { page: DisplayPage; scale: number } | null = null;
  private busy = false;

  constructor(
    private readonly host: HTMLElement,
    private readonly painter: Painter,
  ) {}

  show(page: DisplayPage, scale: number) {
    if (page.unbuilt || this.isShown(page, scale)) return;
    this.wanted = { page, scale };
    if (!this.busy) void this.paint();
  }

  private isShown(page: DisplayPage, scale: number): boolean {
    const { shown } = this;
    if (shown?.scale !== scale || shown.ratio !== devicePixelRatio) return false;
    if (shown.page === page) return shown.revision === displayPageRevision(page);
    // The same picture; only the numbers of its places moved.
    return displayPageIsShiftOf(page, shown.page);
  }

  private async paint() {
    this.busy = true;
    while (this.wanted) {
      const { page, scale } = this.wanted;
      this.wanted = null;
      const next = { page, scale, revision: displayPageRevision(page), ratio: devicePixelRatio };
      try {
        this.host.replaceChildren(await this.painter.paint(page, scale));
        this.shown = next;
      } catch (cause) {
        console.error('A page was not painted.', cause);
      }
    }
    this.busy = false;
  }
}
