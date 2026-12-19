import type * as VaultCore from '$vault-wasm/vault_core';
import type { Api } from '$lib/api';
import {
  DownloadEngine,
  type DownloadSink,
  type FromWorker,
  type Sink,
  type WasmApi,
} from '$lib/transfer/parts';
import type {
  Answer,
  Args,
  CallName,
  EntryKindName,
  FromVault,
  OpenedName,
  Request,
  VaultFailure,
} from './protocol';
import { randomFor } from './random';

/** The rule a name breaks, or undefined; the server's own rules (`sc_names`), compiled into sync-core-wasm. */
type NameRules = { name_problem(name: string): string | undefined };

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
      case 'decryptFile':
        return this.decryptFile(request.args);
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
    const made = core.create_vault(passphrase, this.allowed(name), this.random());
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
  private allowed(name: string): string {
    const problem = this.deps.wasm.name_problem(name);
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
    const sealedName = this.sealed(() => vault.seal_file_name(name, id, this.random()));
    const stream = vault.begin_encrypt(id, BigInt(file.size), BigInt(maxBytes), this.random());
    try {
      const progress = this.progress(job);
      const size = stream.chunk_size();
      const parts: Blob[] = [];
      for (let at = 0; at < file.size; at += size) {
        const chunk = await readChunk(file, at, at + size);
        // A Blob per chunk: the browser may keep it outside the heap, so a large file is never in memory twice.
        parts.push(new Blob([stream.next_chunk(chunk) as Uint8Array<ArrayBuffer>]));
        progress(Math.min(file.size, at + size));
      }
      const envelope = stream.envelope();
      stream.finish();
      return { content: new Blob(parts), name: sealedName, envelope };
    } finally {
      stream.free();
      id.free();
    }
  }

  /**
   * The ordinary verified download with the decryption between it and the place where the file goes: plain bytes
   * become a file only after the last chunk was accepted, so nothing that was altered or cut short is ever kept.
   */
  private async decryptFile(args: Args<'decryptFile'>): Promise<Answer<'decryptFile'>> {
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
      openSink: async () => {
        const { sink } = args;
        const target = sink.kind === 'memory' ? memorySink() : await this.deps.openSink(sink);
        return decryptingSink(stream, target, (failure) => (opening.failure = failure));
      },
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
    return { file: ended.file };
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

/** For a browser without a save dialog. The private browser files of an ordinary download would keep plain text on disk. */
export function memorySink(): Sink {
  let parts: Blob[] = [];
  return {
    async write(block) {
      parts.push(new Blob([block as Uint8Array<ArrayBuffer>]));
    },
    async commit() {
      const file = new File(parts, 'vault-file');
      parts = [];
      return file;
    },
    async discard() {
      parts = [];
    },
  };
}
