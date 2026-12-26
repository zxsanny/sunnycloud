import {
  buildResidentRegionLayoutRequest,
  computeLayout,
  documentRenderEnv,
} from '@betteroffice/docx/editor';
import { createRustMeasureSource, type ResidentFontRequirement } from '@betteroffice/docx/layout';
import {
  applyFrameDelta,
  createDisplayListQueries,
  decodeFrameDelta,
  encodeDisplayListFrameExtras,
  type DisplayListBuildInputs,
  type DisplayListQueries,
  type DisplayPage,
  type RetainedFrame,
} from '@betteroffice/docx/layout/render';
import type { Document } from '@betteroffice/docx/types/document';
import { extractEmbeddedFontFaces } from '@betteroffice/docx/utils';
import type { YrsSession } from '@betteroffice/docx/yrs';
import { configureFontCdn, createFontProvider } from '@betteroffice/fonts';

// The fonts come with the app; without this the library asks another host for the ones it has not.
configureFontCdn({ baseUrl: false });

/** Where everything of the document is on its pages, for the text as it is now. */
export class PageLayout {
  private frame: RetainedFrame | null = null;
  private asked: DisplayListQueries | null = null;
  /** How wide each letter is, in the fonts that are here. */
  private measurement: ReturnType<
    ReturnType<typeof createRustMeasureSource>['measurementConfigForRequirements']
  >;
  private readonly env;
  private readonly fonts;

  private constructor(
    private readonly session: YrsSession,
    private readonly document: Document,
  ) {
    this.env = documentRenderEnv(document);
    this.fonts = createRustMeasureSource({ engine: session, bundled: createFontProvider() });
    this.fonts.setCompat(document.package.settings?.compatibilityFlags);
    // Only what is on the screen is drawn; the other pages are known by their size.
    session.setDisplayRetainBuiltPages(true);
    session.setWindowedIncrementalBuilds(true);
  }

  static async of(session: YrsSession, document: Document): Promise<PageLayout> {
    const layout = new PageLayout(session, document);
    layout.fonts.setEmbeddedFaces(await extractEmbeddedFontFaces(document));
    await layout.load(layout.asksFor());
    return layout;
  }

  /**
   * Loads the fonts that text and formats typed since need, and with them the bold and italic ones of every font in use:
   * the first bold letter would be laid out without its font. True when the pages will look different with them.
   */
  async findFonts(): Promise<boolean> {
    return this.load(everyFace(this.asksFor()));
  }

  private asksFor(): ResidentFontRequirement[] {
    const request = buildResidentRegionLayoutRequest(this.document, 0, this.env);
    return JSON.parse(
      this.session.layoutFontRequirementsJson(JSON.stringify(request)),
    ) as ResidentFontRequirement[];
  }

  /** A font that did not come is asked for again with the next change; until then the ones that are here serve. */
  private async load(needs: ResidentFontRequirement[]): Promise<boolean> {
    await this.fonts.prepareFontRequirements(needs);
    const next = this.fonts.measurementConfigForRequirements(needs);
    if (!next) return false;
    const isNew = JSON.stringify(next.fontChains) !== JSON.stringify(this.measurement?.fontChains);
    this.measurement = next;
    return isNew;
  }

  /** Lays the text out as it is now and builds the pages from `first` to `last`. The ids of the changed ones. */
  update(first: number, last: number): ReadonlySet<bigint> {
    const { session, document, env, measurement } = this;
    if (!measurement) throw new Error('no font could be loaded');
    computeLayout({ document, pageGap: 0, session, renderEnv: env, measurement });
    session.setDisplayWindow(first, last + 1);
    const regions = session.retainedHeadersFootersJson();
    const extras = encodeDisplayListFrameExtras({
      fontChains: measurement.fontChains,
      ...(regions === undefined ? {} : { headersFooters: JSON.parse(regions) as object }),
    } as DisplayListBuildInputs);
    return this.take(session.buildDisplayListFrame(extras, this.frame?.frameEpoch ?? 0));
  }

  /** Builds pages that came into view. */
  build(pages: number[]) {
    const missing = pages.filter((index) => this.pages[index]?.page.unbuilt);
    if (missing.length === 0 || !this.frame) return;
    this.take(this.session.buildDisplayPagesFrame(missing, this.frame.frameEpoch));
  }

  get pages(): RetainedFrame['pages'] {
    return this.frame?.pages ?? [];
  }

  page(index: number): DisplayPage | undefined {
    return this.pages[index]?.page;
  }

  /** Answers where a place is on the pages, and which place is at a point. */
  get where(): DisplayListQueries | null {
    return this.asked;
  }

  destroy() {
    this.asked?.dispose();
    this.fonts.clear();
  }

  private take(bytes: Uint8Array): ReadonlySet<bigint> {
    this.frame = applyFrameDelta(this.frame, decodeFrameDelta(bytes));
    this.asked = createDisplayListQueries(this.frame.displayList, this.session, this.asked, this);
    return this.frame.damagedPageIds;
  }
}

function everyFace(needs: ResidentFontRequirement[]): ResidentFontRequirement[] {
  const all = new Map(needs.map((need) => [need.key, need]));
  for (const need of needs) {
    for (const [bold, italic] of [
      [false, false],
      [true, false],
      [false, true],
      [true, true],
    ] as const) {
      const key = need.key.replace(/\|[01]\|[01]$/, `|${Number(bold)}|${Number(italic)}`);
      if (!all.has(key)) all.set(key, { ...need, key, bold, italic });
    }
  }
  return [...all.values()];
}
