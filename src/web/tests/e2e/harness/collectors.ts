import type { BrowserContext, ConsoleMessage, Page, Request } from '@playwright/test';

/** A `securitypolicyviolation` event of a document of the context. */
export interface CspViolation {
  directive: string;
  blockedURI: string;
  documentURI: string;
  sourceFile: string;
  sample: string;
}

/** An element the DOM observer saw added: a frame-like element (`iframe`, `frame`, `object`, `embed`) or media. */
export interface DomAddition {
  tag: string;
  src: string;
  srcdoc: boolean;
  documentURI: string;
}

export interface NetEntry {
  request: Request;
  url: URL;
  method: string;
  failure: string | null;
  /** Requests of the page sent before `markSignedIn` carry no session cookie by nature. */
  afterSignIn: boolean;
}

/** A request's headers as Chromium's network service sent them (CDP `requestWillBeSentExtraInfo`). */
interface RawSent {
  key: string;
  /** Null until its extra-info event came. */
  headers: Record<string, string> | null;
}

/** Elements whose creation the inline-render checks look for (16 tests.md IT-16-2): frames and media. */
const OBSERVED_TAGS = ['IFRAME', 'FRAME', 'OBJECT', 'EMBED', 'IMG', 'VIDEO', 'AUDIO'];
const BINDING = '__e2eCollect';

// Runs in every document of the context before its own scripts. A report goes to the binding when it is there, else
// waits in a list the binding drains (a document can start before the binding is wired into it).
const INIT_SCRIPT = `(() => {
  const tags = new Set(${JSON.stringify(OBSERVED_TAGS)});
  const send = (kind, detail) => {
    const binding = globalThis.${BINDING};
    if (typeof binding !== 'function') {
      (globalThis.__e2ePending ??= []).push([kind, detail]);
      return;
    }
    for (const [k, d] of globalThis.__e2ePending?.splice(0) ?? []) binding(k, d).catch((e) => console.debug('e2e collector', String(e)));
    binding(kind, detail).catch((e) => console.debug('e2e collector', String(e)));
  };
  document.addEventListener('securitypolicyviolation', (e) => send('csp', {
    directive: e.effectiveDirective, blockedURI: e.blockedURI, documentURI: e.documentURI,
    sourceFile: e.sourceFile, sample: e.sample,
  }), true);
  const seen = (el) => send('dom', {
    tag: el.tagName.toLowerCase(), src: el.getAttribute('src') ?? el.getAttribute('data') ?? '',
    srcdoc: el.hasAttribute('srcdoc'), documentURI: document.documentURI,
  });
  const visit = (node) => {
    if (node.nodeType !== 1) return;
    if (tags.has(node.tagName)) seen(node);
    for (const tag of tags) node.querySelectorAll(tag).forEach(seen);
  };
  new MutationObserver((records) => {
    for (const record of records) {
      if (record.type === 'attributes' && record.attributeName === 'srcdoc') seen(record.target);
      record.addedNodes.forEach(visit);
    }
  }).observe(document, { childList: true, subtree: true, attributes: true, attributeFilter: ['srcdoc'] });
})();`;

/**
 * The page-side logs of one browser context (16 tests.md "Setup"; AC-6): every request of every page and worker
 * (the network log), the CSP violations of every document, the frames and media elements added to any document, and
 * console lines that name the policy (Chromium and Firefox log a violation of a Worker there, not as an event).
 */
export class Collectors {
  readonly csp: CspViolation[] = [];
  readonly dom: DomAddition[] = [];
  readonly net: NetEntry[] = [];
  readonly cspConsole: string[] = [];
  readonly pageErrors: string[] = [];
  private readonly rawSent: RawSent[] = [];
  private signedIn = false;

  static async attach(context: BrowserContext): Promise<Collectors> {
    const logs = new Collectors();
    await context.exposeBinding(
      BINDING,
      (_source, kind: string, detail: CspViolation | DomAddition) => {
        if (kind === 'csp') logs.csp.push(detail as CspViolation);
        else logs.dom.push(detail as DomAddition);
      },
    );
    await context.addInitScript({ content: INIT_SCRIPT });
    context.on('request', (request) => {
      logs.net.push({
        request,
        url: new URL(request.url()),
        method: request.method(),
        failure: null,
        afterSignIn: logs.signedIn,
      });
    });
    context.on('requestfailed', (request) => {
      const entry = logs.net.find((e) => e.request === request);
      if (entry) entry.failure = request.failure()?.errorText ?? 'failed';
    });
    context.on('console', (message: ConsoleMessage) => {
      if (/Content[- ]Security[- ]Policy|Refused to/i.test(message.text()))
        logs.cspConsole.push(message.text());
    });
    context.on('weberror', (error) => logs.pageErrors.push(String(error.error())));
    return logs;
  }

  /** From now on the page holds a session: its requests must carry the cookie. */
  markSignedIn(): void {
    this.signedIn = true;
  }

  /**
   * Chromium only: the headers its network service really sent, kept from CDP. Playwright's own view of a request
   * made while a route is installed (the sign-in's provider step) lacks the headers the network service adds
   * (`Sec-Fetch-*`, `Cookie`), so a header check reads these instead.
   */
  async recordSentHeaders(page: Page): Promise<void> {
    const cdp = await page.context().newCDPSession(page);
    // The two events of one request come in either order: each side waits for the other by requestId. A redirect
    // reuses the id, so each requestWillBeSent opens a new entry and an extra-info fills the oldest open one.
    const open = new Map<string, RawSent[]>();
    const early = new Map<string, Record<string, string>[]>();
    cdp.on('Network.requestWillBeSent', (event) => {
      const sent: RawSent = { key: `${event.request.method} ${event.request.url}`, headers: null };
      this.rawSent.push(sent);
      const waiting = early.get(event.requestId)?.shift();
      if (waiting) sent.headers = waiting;
      else open.set(event.requestId, [...(open.get(event.requestId) ?? []), sent]);
    });
    cdp.on('Network.requestWillBeSentExtraInfo', (event) => {
      const headers = lowerCase(event.headers as Record<string, string>);
      const sent = open.get(event.requestId)?.shift();
      if (sent) sent.headers = headers;
      else early.set(event.requestId, [...(early.get(event.requestId) ?? []), headers]);
    });
    await cdp.send('Network.enable');
  }

  /** The sent headers of a request: Chromium's raw ones when they were recorded, else Playwright's `allHeaders`. */
  async sentHeaders(entry: NetEntry): Promise<Record<string, string>> {
    const key = `${entry.method} ${entry.request.url()}`;
    const sameKey = this.net.filter(
      (e) => e.method === entry.method && e.request.url() === entry.request.url(),
    );
    const raw = this.rawSent.filter((r) => r.key === key)[sameKey.indexOf(entry)];
    return raw?.headers ?? entry.request.allHeaders();
  }

  /** Hosts (`host:port` as the URL names it) the context sent a request to, other than `origin`. */
  foreignHosts(origin: string): string[] {
    const own = new URL(origin).host;
    const hosts = new Set<string>();
    for (const entry of this.net) {
      if (
        entry.url.protocol === 'data:' ||
        entry.url.protocol === 'blob:' ||
        entry.url.protocol === 'about:'
      )
        continue;
      if (entry.url.host !== own) hosts.add(entry.url.host);
    }
    for (const violation of this.csp) {
      const blocked = parseUrl(violation.blockedURI);
      if (blocked && blocked.host && blocked.host !== own) hosts.add(blocked.host);
    }
    return [...hosts].sort();
  }

  /** The API requests (`/api/...` of the origin), in the order they were sent. */
  apiRequests(origin: string): NetEntry[] {
    const own = new URL(origin).host;
    return this.net.filter((e) => e.url.host === own && e.url.pathname.startsWith('/api/'));
  }

  frames(): DomAddition[] {
    return this.dom.filter((d) => ['iframe', 'frame', 'object', 'embed'].includes(d.tag));
  }
}

function lowerCase(headers: Record<string, string>): Record<string, string> {
  return Object.fromEntries(
    Object.entries(headers).map(([name, value]) => [name.toLowerCase(), value]),
  );
}

function parseUrl(text: string): URL | null {
  return URL.canParse(text) ? new URL(text) : null;
}
