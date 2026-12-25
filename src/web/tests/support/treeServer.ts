import { compareCodePoints, nameKey } from '../../src/lib/files/names';
import { account, json, problem } from './http';

export interface Node {
  node_id: string;
  parent_id: string | null;
  kind: 'file' | 'folder';
  name: string;
  state: 'live' | 'tombstone';
  current_revision: string | null;
  size: number | null;
  content_hash: string | null;
  media_type: string | null;
  client_mtime: string | null;
  created_at: string;
  updated_at: string;
  seq: number;
  /** A vault's folder or a node in it; absent elsewhere, as the server answers. */
  vault?: boolean;
}

let counter = 0;
export const uuid = () => `0190bbbb-0000-7000-8000-${String((counter += 1)).padStart(12, '0')}`;

export function makeNode(partial: Partial<Node> & Pick<Node, 'name' | 'kind'>): Node {
  const id = partial.node_id ?? uuid();
  return {
    node_id: id,
    parent_id: null,
    state: 'live',
    current_revision: partial.kind === 'file' ? uuid() : null,
    size: partial.kind === 'file' ? 1234 : null,
    content_hash: partial.kind === 'file' ? id.replace(/-/g, '').padEnd(64, 'a') : null,
    media_type: partial.kind === 'file' ? 'application/octet-stream' : null,
    client_mtime: null,
    created_at: '2026-10-30T10:00:00Z',
    updated_at: '2026-10-30T10:00:00Z',
    seq: 1,
    ...partial,
  };
}

/**
 * A fake of the tree and thumbnail routes: the server's listing order (name key alone, code-point order, files and
 * folders mixed), cursor paging.
 */
export class TreeServer {
  readonly nodes = new Map<string, Node>();
  readonly requests: { method: string; path: string; query: URLSearchParams; body?: unknown }[] =
    [];
  readonly root: Node;
  /** Answer of `POST /thumbnail-states`, by content hash; a hash not listed is left out of the answer. */
  thumbStates: Record<string, string> = {};
  /** What others share with the signed-in person, by share id. */
  readonly shares = new Map<string, { top: Node; role: 'viewer' | 'editor'; owner: string }>();
  /** Whom the signed-in person shares a folder with, by folder id. */
  readonly members = new Map<string, { name: string; role: 'viewer' | 'editor' }[]>();
  /** The cursor `GET /changes/head` answers. */
  head = '1.100';
  /** Delays or fails a route: return a Response (or a promise of one) to answer instead. */
  intercept: ((method: string, path: string) => Response | Promise<Response> | undefined) | null =
    null;

  constructor() {
    this.root = makeNode({ name: '', kind: 'folder', parent_id: null });
    this.nodes.set(this.root.node_id, this.root);
  }

  add(parent: Node, partial: Partial<Node> & Pick<Node, 'name' | 'kind'>): Node {
    const node = makeNode({
      ...(parent.vault ? { vault: true } : {}),
      ...partial,
      parent_id: parent.node_id,
    });
    this.nodes.set(node.node_id, node);
    return node;
  }

  /** Somebody shares `item`, which is not in the tree of the signed-in person; answers the share id. */
  share(item: Node, role: 'viewer' | 'editor' = 'viewer', owner = 'Kim Lee'): string {
    const id = uuid();
    this.nodes.set(item.node_id, item);
    this.shares.set(id, { top: item, role, owner });
    return id;
  }

  childrenOf(id: string): Node[] {
    return [...this.nodes.values()]
      .filter((n) => n.parent_id === id && n.state === 'live')
      .sort((a, b) => compareCodePoints(nameKey(a.name), nameKey(b.name)));
  }

  readonly fetch = async (request: Request): Promise<Response> => {
    const url = new URL(request.url);
    const text = await request.clone().text();
    const body = text === '' ? undefined : JSON.parse(text);
    this.requests.push({
      method: request.method,
      path: url.pathname,
      query: url.searchParams,
      body,
    });
    const forced = this.intercept?.(request.method, url.pathname);
    if (forced) return forced;
    const path = url.pathname;
    if (request.method === 'GET' && path === '/api/v1/accounts/me') return json(account);
    if (request.method === 'GET' && path === '/api/v1/accounts/me/quota') {
      return json({
        limit_bytes: null,
        effective_limit: 100e9,
        used: 38.2e9,
        reserved: 0,
        shared_free: null,
      });
    }
    if (request.method === 'GET' && path === '/api/v1/auth/providers') {
      return json({ providers: [{ key: 'oidc', display_name: 'Google' }], setup_required: false });
    }
    if (request.method === 'GET' && path === '/api/v1/changes/head')
      return json({ cursor: this.head });
    if (request.method === 'GET' && path === '/api/v1/nodes/root') return json(this.root);
    // Nobody else has an account here.
    if (request.method === 'GET' && path === '/api/v1/people') return json({ items: [] });
    const received = /^\/api\/v1\/received-shares(?:\/([^/]+)(\/.*)?)?$/.exec(path);
    if (received)
      return this.received(request.method, received[1], received[2] ?? '', url.searchParams, body);
    const children = /^\/api\/v1\/nodes\/([^/]+)\/children$/.exec(path);
    if (request.method === 'GET' && children)
      return this.listing(children[1] ?? '', url.searchParams);
    const members = /^\/api\/v1\/nodes\/([^/]+)\/members$/.exec(path);
    if (request.method === 'GET' && members) return this.membersOf(members[1] ?? '');
    if (request.method === 'GET' && /^\/api\/v1\/nodes\/[^/]+\/content$/.test(path))
      return new Response('x', { status: 206 });
    const one = /^\/api\/v1\/nodes\/([^/]+)$/.exec(path);
    if (one) return this.node(request.method, one[1] ?? '', url.searchParams, body);
    if (request.method === 'POST' && path === '/api/v1/nodes') return this.create(body);
    if (request.method === 'POST' && path === '/api/v1/thumbnail-states') {
      const states: Record<string, string> = {};
      for (const hash of (body as { content_hashes: string[] }).content_hashes) {
        const state = this.thumbStates[hash];
        if (state) states[hash] = state;
      }
      return json({ states });
    }
    throw new Error(`unplanned request: ${request.method} ${path}`);
  };

  private listing(id: string, query: URLSearchParams): Response {
    if (!this.nodes.has(id)) return problem(404, 'not_found');
    const all = this.childrenOf(id);
    if (query.get('kind') === 'folder') return this.foldersOf(all, query);
    const start = query.get('after') ? Number(query.get('after')?.slice(2)) : 0;
    const limit = Number(query.get('limit') ?? 1000);
    const items = all.slice(start, start + limit);
    const end = start + limit;
    return json({ items, next: end < all.length ? `c:${end}` : null });
  }

  /** The folders alone, by the same cursor: a position among all children. */
  private foldersOf(all: Node[], query: URLSearchParams): Response {
    const start = Number(query.get('after')?.slice(2) ?? 0);
    const limit = Number(query.get('limit') ?? 1000);
    const folders = all.slice(start).filter((node) => node.kind === 'folder');
    const last = folders[limit - 1];
    const next = folders.length > limit && last ? `c:${all.indexOf(last) + 1}` : null;
    return json({ items: folders.slice(0, limit), next });
  }

  private membersOf(id: string): Response {
    const items = (this.members.get(id) ?? []).map((member) => ({
      ...member,
      member_id: `id of ${member.name}`,
      joined_at: null,
      created_at: '2026-12-01T10:00:00Z',
    }));
    return json({ items });
  }

  /** The routes of a share: the item and what is below it. Nothing tells an ended share from an unknown one. */
  private received(
    method: string,
    shareId: string | undefined,
    rest: string,
    query: URLSearchParams,
    body: unknown,
  ): Response {
    if (shareId === undefined) {
      const items = [...this.shares].map(([share_id, { top, role, owner }]) => ({
        share_id,
        owner_id: uuid(),
        owner_name: owner,
        role,
        created_at: '2026-12-01T10:00:00Z',
        item: { ...top, parent_id: null },
      }));
      return json({ items });
    }
    const share = this.shares.get(shareId);
    if (method === 'DELETE' && rest === '') {
      this.shares.delete(shareId);
      return new Response(null, { status: 204 });
    }
    const reach = (id: string | undefined) => {
      const node = this.nodes.get(id ?? '');
      return share && node?.state === 'live' && this.isBelow(node, share.top) ? node : undefined;
    };
    if (!share) return problem(404, 'not_found');
    if (method !== 'GET' && share.role !== 'editor') return problem(403, 'forbidden');
    if (method === 'POST' && rest === '/nodes')
      return reach((body as { parent_id: string }).parent_id)
        ? this.create(body)
        : problem(404, 'not_found');
    const [, id, children] = /^\/nodes\/([^/]+)(\/children)?$/.exec(rest) ?? [];
    if (id === undefined) throw new Error(`unplanned request: ${method} share ${rest}`);
    const node = reach(id);
    if (!node) return problem(404, 'not_found');
    if (children !== undefined) return this.listing(id, query);
    if (method === 'GET') return json(node === share.top ? { ...node, parent_id: null } : node);
    if (node === share.top) return problem(403, 'forbidden');
    if (method === 'DELETE') return this.node(method, id, query);
    const { parent_id } = body as { parent_id?: string };
    if (parent_id !== undefined && !reach(parent_id)) return problem(404, 'not_found');
    return this.patch(node, body);
  }

  private patch(node: Node, body: unknown): Response {
    const { name, parent_id } = body as { name?: string; parent_id?: string };
    Object.assign(node, { name: name ?? node.name, parent_id: parent_id ?? node.parent_id });
    node.seq += 1000;
    return json(node);
  }

  private isBelow(node: Node, top: Node): boolean {
    for (let at: Node | undefined = node; at; at = this.nodes.get(at.parent_id ?? ''))
      if (at === top) return true;
    return false;
  }

  private node(method: string, id: string, query: URLSearchParams, body?: unknown): Response {
    const node = this.nodes.get(id);
    if (!node) return problem(404, 'not_found');
    if (method === 'GET') return json(node);
    if (method === 'PATCH') return this.patch(node, body);
    if (method === 'DELETE') {
      if (node.kind === 'file' && query.get('base_revision') !== node.current_revision) {
        return problem(409, 'edited_since');
      }
      node.state = 'tombstone';
      return new Response(null, { status: 204 });
    }
    throw new Error(`unplanned request: ${method} node`);
  }

  private create(body: unknown): Response {
    const { parent_id, name } = body as { parent_id: string; name: string };
    if (this.childrenOf(parent_id).some((n) => n.name === name))
      return problem(409, 'name_conflict');
    if (name.includes('/')) return problem(422, 'invalid_name');
    const parent = this.nodes.get(parent_id);
    if (!parent) return problem(404, 'parent_not_found');
    return json(this.add(parent, { name, kind: 'folder' }), 201);
  }
}
