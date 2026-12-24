import { json, problem } from './http';
import { UploadServer, type ServerOptions } from './uploadServer';

export const LINK_TOKEN = 'sc_shr_Q7mVb4LpT8wZr1NcY6dHs3EjA5uG0oRkWiPqXe9fK2x';
const LINK_PATH = `/api/v1/public-shares/${LINK_TOKEN}`;
const FOLDER = '0190aaaa-0000-7000-8000-00000000f0f0';

/** What each request of a visitor may say (contract upload_links.md); the real server refuses anything more. */
const MEMBERS: Record<string, string[]> = {
  '/uploads': ['name', 'declared_size', 'client_key'],
  '/commits': ['upload_id', 'name', 'blocklist', 'client_mtime'],
  '/commits:batch': ['commit_id', 'entries'],
};

/** The routes of one upload link in front of the fake upload server: they take less and tell less. */
export class LinkServer {
  readonly inner: UploadServer;
  ended = false;
  bytesLeft = 10_000_000_000;
  /** Answers instead of the server, by "METHOD /rest-of-the-path" with `:id` and `:n`. */
  intercept: (route: string) => Response | Error | undefined = () => undefined;
  readonly routes: string[] = [];
  private readonly keys = new Map<string, string>();
  private readonly finished = new Set<string>();

  constructor(options: ServerOptions = {}) {
    this.inner = new UploadServer({ keepBodies: true, ...options });
  }

  get received() {
    return this.inner.nodes.map((node) => node.name);
  }

  readonly fetch = async (request: Request): Promise<Response> => {
    const url = new URL(request.url);
    if (url.pathname === '/api/v1/server-info') return this.inner.fetch(request);
    if (!url.pathname.startsWith(LINK_PATH)) throw new Error(`not a visitor's: ${url.pathname}`);
    const rest = url.pathname.slice(LINK_PATH.length);
    const route = `${request.method} ${rest.replace(/[0-9a-f]{8}-[0-9a-f-]{27}/g, ':id').replace(/\/blocks\/\d+/, '/blocks/:n')}`;
    this.routes.push(route);
    const answer = this.intercept(route);
    if (answer instanceof Error) throw answer;
    if (answer !== undefined) return answer;
    if (this.ended) return problem(404, 'not_found');
    if (rest === '') {
      return json({
        name: 'Wedding',
        bytes_left: this.bytesLeft,
        expires_at: '2026-12-30T12:00:00Z',
      });
    }
    return this.forward(request, url, rest);
  };

  private async forward(request: Request, url: URL, rest: string): Promise<Response> {
    const init: RequestInit = {
      method: request.method,
      headers: request.headers,
      signal: request.signal,
    };
    let body: Record<string, unknown> = {};
    if (request.method === 'POST') {
      body = (await request.json()) as Record<string, unknown>;
      const extra = Object.keys(body).filter((key) => !MEMBERS[rest]?.includes(key));
      if (extra.length > 0) return problem(400, 'invalid_request');
      if (this.finished.has(String(body.client_key))) return json({ outcome: 'received' });
      init.body = JSON.stringify({ ...body, parent_id: FOLDER });
    } else if (request.method === 'PUT') {
      init.body = await request.arrayBuffer();
    }
    const answer = await this.inner.fetch(new Request(new URL(`/api/v1${rest}`, url), init));
    if (!answer.ok || request.method !== 'POST') return answer;
    const value = (await answer.json()) as Record<string, unknown>;
    if (rest === '/uploads') {
      this.keys.set(String(value.upload_id), String(body.client_key));
      return json(value);
    }
    if (rest === '/commits') {
      this.finished.add(this.keys.get(String(body.upload_id)) ?? '');
      return json({ outcome: 'received' });
    }
    const entries = value.entries as { status: string; code?: string }[];
    return json({
      entries: entries.map(({ status, code }) =>
        status === 'committed' ? { status: 'received' } : { status, code },
      ),
    });
  }
}
