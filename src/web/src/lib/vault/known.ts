/**
 * What this browser remembers of the vaults it has opened (owner decision D53): for each an opaque record of the vault
 * core that holds no key and no passphrase. The core compares it with what the server offers, so that a replaced vault
 * or an older header is noticed. The browser keeps storage per server address, so every key names the account.
 *
 * An account can have several vaults (AZ-4754). Each has a record under the id the server gave it, but that id is never
 * trusted alone: a vault without a record there is looked up by the id its own header carries, so an older header under
 * a new server id is still noticed, and a vault that is in no record is `unfamiliar` when the browser knows others.
 *
 * A vault that somebody shares with the person (ADR-021) has a record of its own beside these.
 */
const VAULT_ID_LEN = 16;
/** Where a header has its vault id (`vault_format.md`): after the version (1 byte) and the counter (8 bytes). */
const HEADER_VAULT_ID_AT = 9;
const RECORD_LEN = 56;

const toText = (record: Uint8Array) => btoa(String.fromCharCode(...record));

function fromText(text: string): Uint8Array {
  try {
    return Uint8Array.from(atob(text), (char) => char.charCodeAt(0));
  } catch (cause) {
    console.warn('The remembered vault record is not readable.', cause);
    return new Uint8Array(0);
  }
}

const counterOf = (record: Uint8Array) =>
  new DataView(record.buffer, record.byteOffset).getBigUint64(VAULT_ID_LEN);

const sameVault = (record: Uint8Array, header: Uint8Array) =>
  record.length === RECORD_LEN &&
  header.length >= HEADER_VAULT_ID_AT + VAULT_ID_LEN &&
  record.subarray(0, VAULT_ID_LEN).every((byte, at) => byte === header[HEADER_VAULT_ID_AT + at]);

/** `unfamiliar`: this browser knows vaults of the account, and this is none of them. */
export type Remembered = Uint8Array | null | 'unfamiliar';

export class KnownRecord {
  /** The stored text of this vault's key when it was last read; another tab may have stored a newer one since. */
  private seen: string | null = null;
  /** The other records of the same vault at the last read, with their text: the next stored record takes their place. */
  private same = new Map<string, string>();
  private readonly key: string;
  /** The one record of a browser that knew one vault per account. It moves to its vault's own key. */
  private readonly oldKey: string;
  private readonly ownPrefix: string;

  constructor(
    accountId: string,
    private readonly storage: Storage,
    vaultId: string,
    private readonly shared: boolean,
  ) {
    this.oldKey = `vault-known:${accountId}`;
    this.ownPrefix = `${this.oldKey}:own:`;
    this.key = shared ? `${this.oldKey}:shared:${vaultId}` : `${this.ownPrefix}${vaultId}`;
  }

  /** The record to give to the core with this header. Text that is not a record goes to it too: the core refuses it. */
  read(header: Uint8Array): Remembered {
    this.same = new Map();
    this.seen = this.storage.getItem(this.key);
    const own = this.seen === null ? null : fromText(this.seen);
    if (this.shared) return own;
    // Another vault than the one of this address, or no record at all: the core refuses it.
    if (own !== null && !sameVault(own, header)) return own;
    const others = this.otherRecords();
    let newest = own;
    for (const { key, text, record } of others) {
      if (!sameVault(record, header)) continue;
      this.same.set(key, text);
      if (newest === null || counterOf(record) > counterOf(newest)) newest = record;
    }
    return newest ?? (others.length > 0 ? 'unfamiliar' : null);
  }

  /**
   * Keeps what the core gave out after it compared the header with the record that `read` returned. When another tab
   * has stored a record meanwhile, that one stays: this one may be older.
   */
  store(record: Uint8Array) {
    if (this.storage.getItem(this.key) !== this.seen) return;
    this.seen = toText(record);
    this.storage.setItem(this.key, this.seen);
    for (const [key, text] of this.same)
      if (this.storage.getItem(key) === text) this.storage.removeItem(key);
    this.same = new Map();
  }

  private otherRecords(): { key: string; text: string; record: Uint8Array }[] {
    const keys = Array.from({ length: this.storage.length }, (_, at) => this.storage.key(at));
    return keys
      .filter((key) => key !== null)
      .filter((key) => key === this.oldKey || key.startsWith(this.ownPrefix))
      .filter((key) => key !== this.key)
      .map((key) => ({ key, text: this.storage.getItem(key) ?? '' }))
      .map(({ key, text }) => ({ key, text, record: fromText(text) }));
  }
}
