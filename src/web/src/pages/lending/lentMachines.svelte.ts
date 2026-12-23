import type { ApiError, Result, StorageMachine } from '$lib/api';
import { formatBytes } from '$lib/format';
import type { LentWatch, StorageMachineGoneFrame, StorageMachineRowFrame } from '$lib/realtime';
import { realtime } from '../../app/realtime';

type Pushed = StorageMachineRowFrame | StorageMachineGoneFrame;

/** `machines` with the pushed row in place of the one of its id, added at the end, or taken out. */
export function applyPushed(machines: readonly StorageMachine[], frame: Pushed): StorageMachine[] {
  if (frame.type === 'storageMachineGone') return machines.filter(({ id }) => id !== frame.id);
  const at = machines.findIndex(({ id }) => id === frame.machine.id);
  return at === -1 ? [...machines, frame.machine] : machines.with(at, frame.machine);
}

/** What a computer is doing, in words; its owner reads this without knowing how lending works. */
export function stateText(machine: StorageMachine): string {
  if (machine.state === 'removed') {
    const files = machine.giving_back;
    if (files === 0) return 'Removed. Asked to erase its copies when it is next on';
    const what = files === 1 ? '1 file' : `${files} files`;
    return `Leaving. It must stay on until it has sent ${what} back to the server`;
  }
  if (machine.needs_new_join) return 'Must join again with a new code';
  if (machine.state === 'waiting_for_join') return 'Waiting for its join code';
  if (machine.last_contact_at === null || machine.limit_bytes === null) return 'Joined';
  return machine.proven_files < machine.files ? 'Getting copies' : 'Up to date';
}

export function spaceText(machine: StorageMachine): string {
  if (machine.used_bytes === null || machine.limit_bytes === null) return 'Not reported yet';
  return `${formatBytes(machine.used_bytes)} of ${formatBytes(machine.limit_bytes)}`;
}

/** Copies that count: the computer has shown that it holds the whole file. */
export function copiesText(machine: StorageMachine): string {
  return `${machine.proven_files} of ${machine.files} checked`;
}

/**
 * The one command for the computer, for the server this page came from. It carries the join code, which works once and for
 * 15 minutes, in the environment: other accounts of that computer can read a program's arguments.
 */
export function joinCommand(origin: string, code: string): string {
  return `SC_JOIN_CODE='${code}' bash -c "$(curl -fsSL ${origin}/lend/lend.sh)" lend ${origin}`;
}

/** Lent computers on a page: read once over REST, then each change is pushed by the server. No timer asks for them. */
export class LentMachines {
  items = $state<StorageMachine[] | null>(null);
  error = $state<ApiError | null>(null);
  /** Pushed while a REST read is on its way, oldest first: the answer must not put an older row back. */
  private during: Pushed[] | null = null;

  constructor(
    private readonly whose: LentWatch,
    private readonly read: () => Promise<Result<StorageMachine[]>>,
  ) {}

  async load() {
    this.error = null;
    const during: Pushed[] = [];
    this.during = during;
    const result = await this.read();
    if (this.during === during) this.during = null;
    if (result.ok) this.items = during.reduce(applyPushed, result.value);
    else this.error = result.error;
  }

  /** After the page's own change: the server looks at once when the socket is live, else the list is read. */
  async refresh() {
    if (!this.watch()) await this.load();
  }

  /** Opens the live channel and reads the list; returns what closes it. */
  open(): () => void {
    realtime.start();
    this.watch();
    void this.load();
    return () => {
      realtime.watchStorageMachines(null);
      realtime.stop();
    };
  }

  private watch(): boolean {
    return realtime.watchStorageMachines({
      whose: this.whose,
      listener: (frame) => {
        this.during?.push(frame);
        if (this.items !== null) this.items = applyPushed(this.items, frame);
      },
    });
  }
}
