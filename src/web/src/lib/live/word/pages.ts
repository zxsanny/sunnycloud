import {
  createCanvasImageResolver,
  displayPageIsShiftOf,
  displayPageRevision,
  GlyphCache,
  rasterizeDisplayPageToBackBuffer,
  type DisplayPage,
} from '@betteroffice/docx/layout/render';
import type { YrsSession } from '@betteroffice/docx/yrs';

/**
 * Finds the pictures that are in the document itself; nothing is fetched because of what a document says. They are
 * written in it as `data:` addresses, which the page's security policy does not load, so they are read as bytes.
 */
function pictures() {
  const sources: string[] = [];
  const tokens = new Map<string, string>();
  const resolve = createCanvasImageResolver({
    media: (token) => pictureOf(sources[Number(token.slice('media:'.length))] ?? ''),
  });
  return (source: string) => {
    if (!source.startsWith('data:')) return null;
    let token = tokens.get(source);
    if (!token) {
      token = `media:${sources.push(source) - 1}`;
      tokens.set(source, token);
    }
    return resolve(token);
  };
}

function pictureOf(source: string) {
  const [, mimeType, base64] = /^data:(image\/[\w.+-]+);base64,(.*)$/s.exec(source) ?? [];
  if (!mimeType || !base64) return null;
  try {
    return { mimeType, bytes: Uint8Array.from(atob(base64), (one) => one.charCodeAt(0)) };
  } catch {
    return null; // Not base64: painted as a grey box.
  }
}

/** Paints pages on canvases, and a page again only when it looks different. */
export class Painter {
  private readonly tools;

  constructor(session: YrsSession) {
    this.tools = {
      resolveImage: pictures(),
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
