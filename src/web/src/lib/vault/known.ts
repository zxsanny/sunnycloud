/**
 * What this browser remembers of the account's vault (owner decision D53): an opaque record of the vault core that
 * holds no key and no passphrase. The core compares it with what the server offers, so that a replaced vault or an
 * older header is noticed. The browser keeps storage per server address, so the key names only the account.
 */
const keyOf = (accountId: string) => `vault-known:${accountId}`;

const toText = (record: Uint8Array) => btoa(String.fromCharCode(...record));

export class KnownRecord {
  /** The stored text when the record was last read; another tab may have stored a newer one since. */
  private seen: string | null = null;

  constructor(
    private readonly accountId: string,
    private readonly storage: Storage,
  ) {}

  /** The record to give to the core. Text that is not a record goes to it too: the core refuses it. */
  read(): Uint8Array | null {
    this.seen = this.storage.getItem(keyOf(this.accountId));
    if (this.seen === null) return null;
    try {
      return Uint8Array.from(atob(this.seen), (char) => char.charCodeAt(0));
    } catch (cause) {
      console.warn('The remembered vault record is not readable.', cause);
      return new Uint8Array(0);
    }
  }

  /**
   * Keeps what the core gave out after it compared the header with the record that `read` returned. When another tab
   * has stored a record meanwhile, that one stays: this one may be older.
   */
  store(record: Uint8Array) {
    const key = keyOf(this.accountId);
    if (this.storage.getItem(key) !== this.seen) return;
    this.seen = toText(record);
    this.storage.setItem(key, this.seen);
  }

  /** Only on the person's word that the vault is a new one, or that the server was restored from a backup. */
  forget() {
    this.seen = null;
    this.storage.removeItem(keyOf(this.accountId));
  }
}
