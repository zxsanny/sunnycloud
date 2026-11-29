import type { Page, Request, Route } from '@playwright/test';

/**
 * Fault rules of the web suites (16 tests.md "Isolation": only the fault injection changes answers). A rule is a
 * Playwright route on one API path of the page under test, so it sits in the browser's own network layer, in every
 * engine, and changes nothing else: every other request goes to the real server untouched.
 *
 * - `answer`: the browser gets the given status, headers and problem body; the request does not reach the server.
 * - `dropAfterSend` (decision D18): the request is re-sent to the server by Playwright's Node client (`route.fetch`)
 *   with the method, URL, headers and body the browser gave the route and the context's cookies; the server's answer
 *   is read and recorded, and the browser's connection is then reset. The server handles a copy of the page's request
 *   (not the browser's own bytes on the wire) while its response never reaches the page.
 *
 * Faults below HTTP (a reset at a byte offset, loss) are the WAN shaper's (`shape-flaky`, environment.md), not these.
 */
export interface RuleMatch {
  method: string;
  /** The URL path, or a test of it. */
  path: string | ((path: string) => boolean);
}

export interface Problem {
  status: number;
  code: string;
  title: string;
  [extra: string]: unknown;
}

export interface Hit {
  url: string;
  method: string;
  /** Only for `dropAfterSend`: what the server answered before the connection was reset. */
  serverStatus?: number;
  serverRequestId?: string;
}

export class FaultRule {
  readonly hits: Hit[] = [];
  private constructor(
    private readonly page: Page,
    private readonly matcher: (url: URL) => boolean,
    private readonly handler: (route: Route) => Promise<void>,
  ) {}

  static async answer(
    page: Page,
    match: RuleMatch,
    problem: Problem,
    headers: Record<string, string> = {},
    times?: number,
  ): Promise<FaultRule> {
    const body = JSON.stringify({ type: 'about:blank', ...problem });
    return FaultRule.install(page, match, times, async (route, rule) => {
      rule.hits.push({ url: route.request().url(), method: route.request().method() });
      await route.fulfill({
        status: problem.status,
        headers: {
          'Content-Type': 'application/problem+json',
          'Cache-Control': 'no-store',
          ...headers,
        },
        body,
      });
    });
  }

  static async dropAfterSend(page: Page, match: RuleMatch, times?: number): Promise<FaultRule> {
    return FaultRule.install(page, match, times, async (route, rule) => {
      const answer = await route.fetch({ maxRedirects: 0 });
      rule.hits.push({
        url: route.request().url(),
        method: route.request().method(),
        serverStatus: answer.status(),
        serverRequestId: answer.headers()['x-request-id'],
      });
      await route.abort('connectionreset');
    });
  }

  private static async install(
    page: Page,
    match: RuleMatch,
    times: number | undefined,
    act: (route: Route, rule: FaultRule) => Promise<void>,
  ): Promise<FaultRule> {
    const pathMatches =
      typeof match.path === 'string' ? (p: string) => p === match.path : match.path;
    const matcher = (url: URL) => pathMatches(url.pathname);
    let left = times ?? Number.POSITIVE_INFINITY;
    const rule: FaultRule = new FaultRule(page, matcher, async (route: Route) => {
      if (!sameMethod(route.request(), match.method) || left <= 0) {
        await route.fallback();
        return;
      }
      left -= 1;
      await act(route, rule);
    });
    await page.route(matcher, rule.handler);
    return rule;
  }

  async remove(): Promise<void> {
    await this.page.unroute(this.matcher, this.handler);
  }
}

function sameMethod(request: Request, method: string): boolean {
  return request.method().toUpperCase() === method.toUpperCase();
}
