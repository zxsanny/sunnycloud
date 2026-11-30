import type { Api, ApiError } from '$lib/api';
import { nameKey } from '$lib/files';
import { UPLOAD_ERROR_TEXT, uploadErrorOfCode } from './errors';
import { refuse, type Refusal, type UploadSelection } from './jobs';

export type FolderResult = { ok: true; value: string } | Refusal;

/** The item's path inside the selection: `relativePath`, or the browser's own for a folder pick; '' for a plain file. */
export function relativePathOf(item: UploadSelection[number]): string {
  const path =
    'file' in item ? (item.relativePath ?? item.file.webkitRelativePath) : item.webkitRelativePath;
  return (path ?? '')
    .split('/')
    .filter((part) => part !== '')
    .join('/');
}

export function fileOf(item: UploadSelection[number]): File {
  return 'file' in item ? item.file : item;
}

/** `Top/sub/a.txt` → `Top/sub`; a path without a folder → ''. */
export function folderOf(path: string): string {
  const cut = path.lastIndexOf('/');
  return cut === -1 ? '' : path.slice(0, cut);
}

/**
 * Creates the folders of a folder upload under the target folder, each once, parents before children, and remembers
 * their ids for the life of the upload. A folder whose name is already taken by a folder is used as it is (the upload
 * adds to it); a name taken by a file refuses that folder.
 */
export class FolderMaker {
  private readonly made = new Map<string, string>();
  private readonly making = new Map<string, Promise<FolderResult>>();

  constructor(
    private readonly api: Api,
    private readonly targetId: string,
  ) {}

  /** The id of a folder already made (the target for ''), without asking the server. */
  known(dir: string): string | undefined {
    return dir === '' ? this.targetId : this.made.get(dir);
  }

  ensure(dir: string): Promise<FolderResult> {
    const known = this.known(dir);
    if (known !== undefined) return Promise.resolve({ ok: true, value: known });
    let pending = this.making.get(dir);
    if (pending === undefined) {
      pending = this.create(dir);
      this.making.set(dir, pending);
    }
    return pending;
  }

  /** A throw (an answer the API client does not turn into a result) leaves no entry: the next `ensure` asks again. */
  private async create(dir: string): Promise<FolderResult> {
    try {
      return await this.createOnce(dir);
    } catch (cause) {
      this.making.delete(dir);
      throw cause;
    }
  }

  private async createOnce(dir: string): Promise<FolderResult> {
    const parent = await this.ensure(folderOf(dir));
    if (!parent.ok) return parent;
    const name = dir.slice(dir.lastIndexOf('/') + 1);
    const created = await this.api.postNode(parent.value, name);
    let id: string | Refusal;
    if (created.ok) id = created.value.node_id;
    else if (created.error.code === 'name_conflict') id = await this.existing(parent.value, name);
    else id = refusal(name, created.error);
    if (typeof id !== 'string') return id;
    this.made.set(dir, id);
    this.making.delete(dir);
    return { ok: true, value: id };
  }

  /** The folder that holds the name, read page by page from the listing. */
  private async existing(parentId: string, name: string): Promise<string | Refusal> {
    const key = nameKey(name);
    let after: string | null = null;
    do {
      const page = await this.api.getNodeChildren(parentId, after);
      if (!page.ok) return refusal(name, page.error);
      const held = page.value.items.find(
        (item) => item.state === 'live' && nameKey(item.name) === key,
      );
      if (held?.kind === 'folder') return held.node_id;
      if (held) {
        return refuse(
          'Failed',
          `The folder "${name}" could not be created: a file with that name is already there.`,
        );
      }
      after = page.value.next;
    } while (after !== null);
    // Taken a moment ago and gone now (deleted in another tab): the next attempt can create it.
    return refuse('Failed', `The folder "${name}" could not be created. Try again.`);
  }
}

function refusal(name: string, error: ApiError): Refusal {
  const code = error.kind === 'network' ? 'Network' : uploadErrorOfCode(error.code);
  return refuse(code, `The folder "${name}" could not be created: ${UPLOAD_ERROR_TEXT[code]}`);
}
