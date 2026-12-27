import type { BrowserContext, Route, WebSocketRoute } from '@playwright/test';
import { ContentServer } from '../support/contentServer';
import { json, problem } from '../support/http';
import { changeBytes, helloBytes } from '../support/realtimeFrames';
import { TreeServer } from '../support/treeServer';
import { UploadServer, type Committed, type ServerOptions } from '../support/uploadServer';

const PNG = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==',
  'base64',
);
const MEDIA: Record<string, string> = { jpg: 'image/jpeg', png: 'image/png', txt: 'text/plain' };

interface Vault {
  id: string;
  root: string;
  header: string;
  changes: number;
  failures: number;
}

/**
 * The server a page talks to in the light browser specs: the tree, upload and content fakes of the unit tests behind
 * one route table, and a realtime socket the spec can push frames into. Uploaded files appear in the listing.
 */
export class FakeApi {
  readonly tree = new TreeServer();
  readonly uploads: UploadServer;
  readonly content = new ContentServer();
  readonly sockets: WebSocketRoute[] = [];
  /** The account's vaults as the server keeps them, oldest first. */
  readonly vaults: Vault[] = [];
  private mirrored = 0;
  private seq = 200;

  constructor(options: ServerOptions = {}) {
    this.uploads = new UploadServer(options);
  }

  async attach(context: BrowserContext) {
    await context.route('**/api/v1/**', (route) => this.answer(route));
    await context.routeWebSocket(/\/api\/v1\/realtime/, (socket) => {
      this.sockets.push(socket);
      socket.send(Buffer.from(helloBytes()));
    });
  }

  push(frame: Uint8Array) {
    for (const socket of this.sockets) socket.send(Buffer.from(frame));
  }

  private async answer(route: Route) {
    const source = route.request();
    const method = source.method();
    const posted = source.postDataBuffer();
    const request = new Request(source.url(), {
      method,
      headers: source.headers(),
      body: method === 'GET' || method === 'HEAD' || !posted ? undefined : new Uint8Array(posted),
    });
    const response = await this.dispatch(request);
    this.mirror();
    await route.fulfill({
      status: response.status,
      headers: Object.fromEntries(response.headers),
      body: Buffer.from(await response.arrayBuffer()),
    });
  }

  private async dispatch(request: Request): Promise<Response> {
    const path = new URL(request.url).pathname;
    const node = /^\/api\/v1\/nodes\/([^/]+)(\/content)?$/.exec(path);
    if (/^\/api\/v1\/(server-info|staged-uploads|uploads|commits)/.test(path)) {
      return this.uploads.fetch(request);
    }
    if (path.startsWith('/api/v1/vaults')) return this.vaultRoute(request, path);
    if (/^\/api\/v1\/nodes\/[^/]+\/thumbnail/.test(path)) {
      return new Response(PNG, { headers: { 'Content-Type': 'image/png' } });
    }
    if (/^\/api\/v1\/revisions\//.test(path)) return this.content.fetch(request);
    if (node && (node[2] || this.content.files.has(node[1] ?? ''))) {
      return this.content.fetch(request);
    }
    return this.tree.fetch(request);
  }

  private async vaultRoute(request: Request, path: string): Promise<Response> {
    const body = request.method === 'GET' ? {} : JSON.parse((await request.text()) || '{}');
    if (path === '/api/v1/vaults' && request.method === 'POST') {
      const { root_node_id: root, header } = body;
      const id = `vault-${this.vaults.length + 1}`;
      this.vaults.push({ id, root, header, changes: 0, failures: 0 });
      const folder = this.tree.nodes.get(root);
      if (folder) folder.vault = true;
    }
    if (path === '/api/v1/vaults' && request.method === 'GET') {
      return json({ items: this.vaults.map(({ id, root }) => ({ id, root_node_id: root })) });
    }
    const vault =
      request.method === 'POST' && path === '/api/v1/vaults'
        ? this.vaults.at(-1)
        : this.vaults.find(({ id }) => id === path.split('/')[4]);
    if (vault === undefined) return problem(404, 'not_found');
    if (path.endsWith('/unlock-failures')) {
      vault.failures += 1;
      return new Response(null, { status: 204 });
    }
    if (request.method === 'PUT') {
      if (request.headers.get('If-Match') !== `"${vault.changes}"`)
        return problem(412, 'precondition_failed');
      vault.header = body.header;
      vault.changes += 1;
    }
    const answer = json({ id: vault.id, root_node_id: vault.root, header: vault.header });
    answer.headers.set('ETag', `"${vault.changes}"`);
    return answer;
  }

  /** The file whose current revision is `base` has a new one. */
  private nextVersion(
    { id, bytes, clientMeta, base }: NonNullable<Committed['revision']>,
    size: number,
  ) {
    const node = [...this.tree.nodes.values()].find((one) => one.current_revision === base);
    if (!node) throw new Error('a save on a revision that is not the current one');
    Object.assign(node, { current_revision: id, size });
    this.content.files.set(id, { name: node.name, bytes, clientMeta });
  }

  /** A committed upload becomes a file of its folder, as the real server's listing shows it. */
  private mirror() {
    for (const upload of this.uploads.nodes.slice(this.mirrored)) {
      if (upload.revision?.base !== undefined) {
        this.nextVersion(upload.revision, upload.size);
        continue;
      }
      const parent = this.tree.nodes.get(upload.parentId);
      const extension = upload.name.split('.').pop() ?? '';
      if (parent) {
        this.tree.add(parent, {
          node_id: upload.nodeId,
          name: upload.name,
          kind: 'file',
          size: upload.size,
          content_hash: upload.contentHash,
          media_type: MEDIA[extension] ?? 'application/octet-stream',
          ...(upload.revision && { current_revision: upload.revision.id }),
        });
        if (upload.revision) {
          const { id, bytes, clientMeta } = upload.revision;
          this.content.files.set(id, { name: upload.name, bytes, clientMeta });
        }
        const mediaType = MEDIA[extension] ?? 'application/octet-stream';
        this.seq += 1;
        this.push(
          changeBytes({
            seq: this.seq,
            nodeId: upload.nodeId,
            revisionId: upload.revision?.id,
            parentId: upload.parentId,
            name: upload.name,
            contentHash: upload.contentHash,
            mediaType,
            size: upload.size,
            thumb: mediaType.startsWith('image/') ? 1 : 0,
          }),
        );
      }
    }
    this.mirrored = this.uploads.nodes.length;
  }
}
