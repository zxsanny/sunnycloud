import type * as VaultCore from '$vault-wasm/vault_core';
import type { Api } from '$lib/api';
import {
  DownloadEngine,
  ZipWriter,
  crc32,
  memorySink,
  type DownloadSink,
  type FromWorker,
  type Sink,
  type WasmApi,
} from '$lib/transfer/parts';
import type {
  Answer,
  Args,
  CallName,
  Encrypted,
  EntryKindName,
  FromVault,
  OpenedName,
  Request,
  VaultFailure,
} from './protocol';
import { randomFor } from './random';

/** The rule a name breaks, or undefined; the server's own rules (`sc_names`), compiled into sync-core-wasm. */
type NameRules = {
  name_problem(name: string): string | undefined;
  entry_name_problem(name: string): string | undefined;
};

export interface VaultEngineDeps {
  core: typeof VaultCore;
  wasm: WasmApi & NameRules;
  api: Api;
  post: (message: FromVault) => void;
  openSink: (spec: DownloadSink) => Promise<Sink>;
}

const PROGRESS_EVERY_MS = 100;

class Refused extends Error {
  constructor(readonly failure: VaultFailure) {
    super(failure.code);
  }
}

/** The vault core's errors carry their name and their fields; anything else is a fault of this code. */
export function failureOf(cause: unknown): VaultFailure {
  if (cause instanceof Refused) return cause.failure;
  if (cause instanceof Error) {
    const { limit } = cause as Error & { limit?: number };
    return limit === undefined ? { code: cause.name } : { code: cause.name, detail: limit };
  }
  return { code: 'Internal' };
}

/**
 * The vault Worker's logic, apart from the Worker shell so Node can run it. It holds the one open vault. All
 * cryptography is the vault core's; a file passes through it chunk by chunk.
 */
export class VaultEngine {
  private vault: VaultCore.OpenVault | null = null;
  private zip: ZipWriter | null = null;
  /** Counts the zips that were started or given up: only the newest start may open one. */
  private zips = 0;

  constructor(private readonly deps: VaultEngineDeps) {}

  /** Never rejects: every end is an `answer`. */
  async handle(request: Request): Promise<void> {
    const { id } = request;
    try {
      const value = await this.run(request);
      this.deps.post({ type: 'answer', id, ok: true, value });
    } catch (cause) {
      this.deps.post({ type: 'answer', id, ok: false, failure: failureOf(cause) });
    }
  }

  private run(request: Request): Promise<Answer<CallName>> | Answer<CallName> {
    switch (request.call) {
      case 'checkPassphrase':
        this.deps.core.check_passphrase(request.args.passphrase);
        return null;
      case 'generatePassphrase':
        return this.deps.core.generate_passphrase(this.random());
      case 'create':
        return this.create(request.args);
      case 'unlock':
        return this.unlock(request.args);
      case 'changePassphrase':
        return this.changePassphrase(request.args);
      case 'newRecoveryKey':
        return this.newRecoveryKey(request.args);
      case 'openNames':
        return request.args.entries.map(({ listed, kind }) => this.openName(listed, kind));
      case 'sealFolderName':
        return this.sealFolderName(request.args.name);
      case 'renameEntry':
        return this.renameEntry(request.args);
      case 'encryptFile':
        return this.encryptFile(request.args);
      case 'encryptVersion':
        return this.encryptVersion(request.args);
      case 'decryptFile':
        return this.decryptFile(request.args);
      case 'zipOpen':
        return this.zipOpen(request.args);
      case 'zipFolder':
        return this.zipFolder(request.args);
      case 'zipFile':
        return this.zipFile(request.args);
      case 'zipFinish':
        return this.zipFinish();
      case 'zipAbort':
        return this.zipAbort();
    }
  }

  private random(): Uint8Array {
    return randomFor(this.deps.core);
  }

  private open(): VaultCore.OpenVault {
    if (this.vault === null) throw new Refused({ code: 'Closed' });
    return this.vault;
  }

  /** One vault at a time: the one before is locked first. */
  private hold(vault: VaultCore.OpenVault) {
    this.vault?.lock();
    this.vault = vault;
  }

  private create({ passphrase, name }: Args<'create'>): Answer<'create'> {
    const { core } = this.deps;
    const made = core.create_vault(
      passphrase,
      // The vault itself is a folder of the drive, with the length limit of one.
      this.allowed(name, this.deps.wasm.name_problem(name)),
      this.random(),
    );
    this.hold(made.vault);
    const answer = {
      header: made.header_bytes,
      recoveryKey: made.recovery_key,
      known: this.open().known(),
    };
    made.free();
    return answer;
  }

  private unlock({ header, secret, with: by, known }: Args<'unlock'>): Answer<'unlock'> {
    const { core } = this.deps;
    const call = by === 'passphrase' ? core.unlock : core.unlock_with_recovery;
    this.hold(call(header, secret, known ?? undefined));
    return { known: this.open().known() };
  }

  private changePassphrase(args: Args<'changePassphrase'>): Answer<'changePassphrase'> {
    const { header, passphrase, known } = args;
    const changed = this.open().rewrap_header(
      header,
      passphrase,
      known ?? undefined,
      this.random(),
    );
    const answer = { header: changed.header_bytes, known: changed.known };
    changed.free();
    return answer;
  }

  private newRecoveryKey(args: Args<'newRecoveryKey'>): Answer<'newRecoveryKey'> {
    const { header, passphrase, known } = args;
    const renewed = this.open().new_recovery_key(
      header,
      passphrase,
      known ?? undefined,
      this.random(),
    );
    const answer = {
      header: renewed.header_bytes,
      known: renewed.known,
      recoveryKey: renewed.recovery_key,
    };
    renewed.free();
    return answer;
  }

  /** The server cannot read a name, so the ordinary rules are applied here, before it is sealed. */
  private allowed(name: string, problem = this.deps.wasm.entry_name_problem(name)): string {
    if (problem !== undefined) throw new Refused({ code: 'NameNotAllowed', detail: problem });
    return name;
  }

  private kind(kind: EntryKindName): VaultCore.EntryKind {
    const { EntryKind } = this.deps.core;
    return kind === 'file' ? EntryKind.File : EntryKind.Folder;
  }

  private openName(listed: string, kind: EntryKindName): OpenedName | null {
    const vault = this.open();
    try {
      const entry = vault.open_name(listed, this.kind(kind));
      const opened = { name: entry.name, serverSuffix: entry.server_suffix };
      entry.free();
      return opened;
    } catch (cause) {
      // Altered, or made by a newer version: this one entry is unreadable, the rest of the folder still shows.
      if (['NameRejected', 'UnknownVersion'].includes(failureOf(cause).code)) return null;
      throw cause;
    }
  }

  private fileId(listed: string): VaultCore.FileId {
    const entry = this.open().open_name(listed, this.deps.core.EntryKind.File);
    const id = entry.file_id;
    entry.free();
    if (id === undefined) throw new Refused({ code: 'NameRejected' });
    return id;
  }

  private renameEntry({ listed, kind, name }: Args<'renameEntry'>): string {
    if (kind === 'folder') return this.sealFolderName(name);
    const vault = this.open();
    this.allowed(name);
    const id = this.fileId(listed);
    try {
      return this.sealed(() => vault.seal_file_name(name, id, this.random()));
    } finally {
      id.free();
    }
  }

  private sealFolderName(name: string): string {
    const vault = this.open();
    this.allowed(name);
    return this.sealed(() => vault.seal_folder_name(name, this.random()));
  }

  /** The core says `TooLarge` of a name and of a file; the page has to know which. */
  private sealed(seal: () => string): string {
    try {
      return seal();
    } catch (cause) {
      const failure = failureOf(cause);
      throw failure.code === 'TooLarge' ? new Refused({ ...failure, code: 'NameTooLong' }) : cause;
    }
  }

  private async encryptFile(args: Args<'encryptFile'>): Promise<Answer<'encryptFile'>> {
    const { file, maxBytes, job } = args;
    const vault = this.open();
    const name = this.allowed(args.name);
    const id = this.deps.core.new_file_id(this.random());
    try {
      const sealedName = this.sealed(() => vault.seal_file_name(name, id, this.random()));
      const content = await this.encrypt(file, id, maxBytes, this.progress(job));
      return { ...content, name: sealedName };
    } finally {
      id.free();
    }
  }

  private async encryptVersion(args: Args<'encryptVersion'>): Promise<Answer<'encryptVersion'>> {
    const id = this.fileId(args.listed);
    try {
      return await this.encrypt(args.file, id, args.maxBytes, () => undefined);
    } finally {
      id.free();
    }
  }

  private async encrypt(
    file: Blob,
    id: VaultCore.FileId,
    maxBytes: number,
    progress: (bytesDone: number) => void,
  ): Promise<{ content: Blob; envelope: string }> {
    const vault = this.open();
    const stream = vault.begin_encrypt(id, BigInt(file.size), BigInt(maxBytes), this.random());
    try {
      const size = stream.chunk_size();
      const parts: Blob[] = [];
      // An empty file is one empty chunk: without a last chunk it would count as cut short.
      for (let at = 0; at === 0 || at < file.size; at += size) {
        const chunk = await readChunk(file, at, at + size);
        // A Blob per chunk: the browser may keep it outside the heap, so a large file is never in memory twice.
        parts.push(new Blob([stream.next_chunk(chunk) as Uint8Array<ArrayBuffer>]));
        progress(Math.min(file.size, at + size));
      }
      const envelope = stream.envelope();
      stream.finish();
      return { content: new Blob(parts), envelope };
    } finally {
      stream.free();
    }
  }

  private async decryptFile(args: Args<'decryptFile'>): Promise<Answer<'decryptFile'>> {
    const { sink } = args;
    return { file: await this.decrypt(args, () => this.target(sink)) };
  }

  /** In memory without a save dialog: a private browser file, as an ordinary download uses, would keep plain text on disk. */
  private async target(sink: Args<'decryptFile'>['sink']): Promise<Sink> {
    return sink.kind === 'memory' ? memorySink() : this.deps.openSink(sink);
  }

  /**
   * The ordinary verified download with the decryption between it and the place where the file goes: plain bytes
   * become a file only after the last chunk was accepted, so nothing that was altered or cut short is ever kept.
   */
  private async decrypt(args: Encrypted, openTarget: () => Promise<Sink>): Promise<File | null> {
    const vault = this.open();
    const id = this.fileId(args.listed);
    const stream = vault.begin_decrypt(id, args.envelope);
    id.free();
    const opening = { failure: null as VaultFailure | null };
    const ended = { file: null as File | null, failure: null as VaultFailure | null };
    const progress = this.progress(args.job);
    const engine = new DownloadEngine({
      wasm: this.deps.wasm,
      api: this.deps.api,
      openSink: async () =>
        decryptingSink(stream, await openTarget(), (failure) => (opening.failure = failure)),
      post: (message: FromWorker) => {
        if (message.type === 'downloadProgress') progress(message.bytesDone);
        if (message.type === 'downloadDone') ended.file = message.file ?? null;
        if (message.type === 'downloadFailed') ended.failure = { code: message.reason };
      },
    });
    try {
      const { source, size, hash, job } = args;
      // The engine gives `sink` only to `openSink` above, which does not read it.
      const unused = { kind: 'opfs', name: '' } as const;
      await engine.handle({ type: 'download', job, source, size, hash, sink: unused });
    } finally {
      stream.free();
    }
    const failure = opening.failure ?? ended.failure;
    if (failure !== null) throw new Refused(failure);
    return ended.file;
  }

  private async zipOpen({ sink }: Args<'zipOpen'>): Promise<null> {
    await this.zipAbort();
    const { zips } = this;
    const zip = new ZipWriter(await saving(() => this.target(sink)));
    if (zips !== this.zips) {
      await this.drop(zip);
      throw new Refused({ code: 'Cancelled' });
    }
    this.zip = zip;
    return null;
  }

  private openZip(): ZipWriter {
    if (this.zip === null) throw new Refused({ code: 'Cancelled' });
    return this.zip;
  }

  private async zipFolder({ path, modified }: Args<'zipFolder'>): Promise<null> {
    const zip = this.openZip();
    await saving(() => zip.addFolder(path, new Date(modified)));
    return null;
  }

  /** The file is held in memory until it is whole: what cannot be used must not be in the zip already. */
  private async zipFile(args: Args<'zipFile'>): Promise<null> {
    const zip = this.openZip();
    let crc = 0;
    const file = await this.decrypt(args, async () => {
      const memory = memorySink();
      return {
        ...memory,
        write: (block) => {
          // The zip was given up: this ends the download of the file too.
          if (this.zip !== zip) throw new Refused({ code: 'Cancelled' });
          crc = crc32(block, crc);
          return memory.write(block);
        },
      };
    });
    if (this.zip !== zip) throw new Refused({ code: 'Cancelled' });
    await saving(() => zip.addFile(args.path, file ?? new Blob(), crc, new Date(args.modified)));
    return null;
  }

  private async zipFinish(): Promise<Answer<'zipFinish'>> {
    const zip = this.openZip();
    const file = await saving(() => zip.finish());
    this.zip = null;
    return { file };
  }

  private async zipAbort(): Promise<null> {
    const { zip } = this;
    this.zip = null;
    this.zips += 1;
    if (zip !== null) await this.drop(zip);
    return null;
  }

  private async drop(zip: ZipWriter) {
    try {
      await zip.discard();
    } catch (cause) {
      // The browser may refuse to remove the file; what it holds was never finished.
      console.warn('The unfinished zip could not be removed.', cause);
    }
  }

  private progress(job: string): (bytesDone: number) => void {
    let last = 0;
    return (bytesDone) => {
      const now = Date.now();
      if (now - last < PROGRESS_EVERY_MS) return;
      last = now;
      this.deps.post({ type: 'progress', job, bytesDone });
    };
  }
}

/** Any trouble with the place where the zip goes is one failure for the page. */
async function saving<T>(work: () => Promise<T>): Promise<T> {
  try {
    return await work();
  } catch (cause) {
    console.warn('The zip could not be written.', cause);
    throw new Refused({ code: 'SaveFailed' });
  }
}

async function readChunk(file: Blob, from: number, to: number): Promise<Uint8Array> {
  try {
    return new Uint8Array(await file.slice(from, to).arrayBuffer());
  } catch (cause) {
    console.warn('A file could not be read.', cause);
    throw new Refused({ code: 'FileUnreadable' });
  }
}

/** Cuts what arrives into the chunks of the file, decrypts each, and passes the plain bytes on. */
export function decryptingSink(
  stream: VaultCore.FileStream,
  target: Sink,
  failed: (failure: VaultFailure) => void,
): Sink {
  const chunk = new Uint8Array(stream.chunk_size());
  let filled = 0;
  const guarded = <T>(call: () => T): T => {
    try {
      return call();
    } catch (cause) {
      failed(failureOf(cause));
      throw cause;
    }
  };
  const pass = (bytes: Uint8Array) => target.write(guarded(() => stream.next_chunk(bytes)));
  return {
    async write(block) {
      let from = 0;
      while (from < block.length) {
        const take = Math.min(block.length - from, chunk.length - filled);
        chunk.set(block.subarray(from, from + take), filled);
        filled += take;
        from += take;
        if (filled === chunk.length) {
          await pass(chunk);
          filled = 0;
        }
      }
    },
    async commit() {
      if (filled > 0) await pass(chunk.subarray(0, filled));
      guarded(() => stream.finish());
      return target.commit();
    },
    discard: () => target.discard(),
  };
}
