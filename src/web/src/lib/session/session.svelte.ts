import { api, type Account } from '$lib/api';

export type SessionStatus = 'idle' | 'loading' | 'ready' | 'signed-out' | 'failed';

/** The signed-in account (the session profile), read from the server; the cookie itself is never touched. */
class SessionState {
  status = $state<SessionStatus>('idle');
  account = $state<Account | null>(null);

  private pending: Promise<void> | null = null;
  /** Bumped by sign-out: a profile read that started before it must not bring the old account back. */
  private generation = 0;

  /** Reads the session profile; a call while one is in flight shares it (the shell and the page both ask). */
  load(): Promise<void> {
    if (this.pending !== null) return this.pending;
    const reading: Promise<void> = this.read().finally(() => {
      if (this.pending === reading) this.pending = null;
    });
    this.pending = reading;
    return reading;
  }

  /** Reads the profile once more when the last read failed; true when it did. The server can be reached again. */
  async recover(): Promise<boolean> {
    // A read that began before the server was back may still fail.
    if (this.pending !== null) await this.pending;
    if (this.status !== 'failed') return false;
    await this.load();
    return true;
  }

  private async read() {
    const started = this.generation;
    this.status = 'loading';
    const result = await api.getAccountsMe();
    if (started !== this.generation) return;
    if (result.ok) {
      this.account = result.value;
      this.status = 'ready';
    } else {
      this.account = null;
      this.status = result.error.status === 401 ? 'signed-out' : 'failed';
    }
  }

  async signOut(): Promise<boolean> {
    const result = await api.deleteSessionsCurrent();
    if (result.ok) {
      this.generation += 1;
      this.pending = null;
      this.account = null;
      this.status = 'signed-out';
    }
    return result.ok;
  }
}

export const session = new SessionState();
