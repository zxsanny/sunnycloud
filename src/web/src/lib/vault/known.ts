/**
 * What this browser remembers of the account's vault (owner decision D53): an opaque record of the vault core that
 * holds no key and no passphrase. The core compares it with what the server offers, so that a replaced vault or an
 * older header is noticed. The browser keeps storage per server address, so the key names the account, and for a vault
 * somebody shares with the person also that vault (ADR-021): their own vault and a shared one never refuse each other.
 * The own vault's key holds no vault id, so a vault that replaced it is still noticed.
 */
const keyOf = (accountId: string, sharedVault: string | null) =>
  sharedVault === null
    ? `vault-known:${accountId}`
    : `vault-known:${accountId}:shared:${sharedVault}`;

const toText = (record: Uint8Array) => btoa(String.fromCharCode(...record));

export class KnownRecord {
  /** The stored text when the record was last read; another tab may have stored a newer one since. */
  private seen: string | null = null;

  private readonly key: string;

  constructor(
    accountId: string,
    private readonly storage: Storage,
    sharedVault: string | null = null,
  ) {
    this.key = keyOf(accountId, sharedVault);
  }

  /** The record to give to the core. Text that is not a record goes to it too: the core refuses it. */
  read(): Uint8Array | null {
    this.seen = this.storage.getItem(this.key);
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
    if (this.storage.getItem(this.key) !== this.seen) return;
    this.seen = toText(record);
    this.storage.setItem(this.key, this.seen);
  }

  /** Only on the person's word that the vault is a new one, or that the server was restored from a backup. */
  forget() {
    this.seen = null;
    this.storage.removeItem(this.key);
  }
}
