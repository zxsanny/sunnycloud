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
  private readonly env;
  private readonly fonts;

  private constructor(
    private readonly session: YrsSession,
    private readonly document: Document,
    private needs: ResidentFontRequirement[],
  ) {
    this.env = documentRenderEnv(document);
    this.fonts = createRustMeasureSource({ engine: session, bundled: createFontProvider() });
    this.fonts.setCompat(document.package.settings?.compatibilityFlags);
    // Only what is on the screen is drawn; the other pages are known by their size.
    session.setDisplayRetainBuiltPages(true);
    session.setWindowedIncrementalBuilds(true);
  }

  static async of(session: YrsSession, document: Document): Promise<PageLayout> {
    const layout = new PageLayout(session, document, []);
    layout.fonts.setEmbeddedFaces(await extractEmbeddedFontFaces(document));
    await layout.findFonts();
    return layout;
  }

  /** Loads the fonts that text and formats typed since need. True when the pages will look different with them. */
  async findFonts(): Promise<boolean> {
    const request = buildResidentRegionLayoutRequest(this.document, 0, this.env);
    const needs = JSON.parse(
      this.session.layoutFontRequirementsJson(JSON.stringify(request)),
    ) as ResidentFontRequirement[];
    const before = JSON.stringify(this.measurement()?.fontChains);
    await this.fonts.prepareFontRequirements(needs);
    this.needs = needs;
    return JSON.stringify(this.measurement()?.fontChains) !== before;
  }

  /** Lays the text out as it is now and builds the pages from `first` to `last`. The ids of the changed ones. */
  update(first: number, last: number): ReadonlySet<bigint> {
    const { session, document, env } = this;
    const measurement = this.measurement();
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

  private measurement() {
    return this.fonts.measurementConfigForRequirements(this.needs);
  }
}
