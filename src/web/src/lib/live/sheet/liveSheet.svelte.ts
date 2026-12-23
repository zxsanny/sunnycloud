import {
  LiveConnection,
  MOST_BYTES,
  type ContentFrame,
  type LiveOptions,
} from '../connection.svelte';
import { Engine, startWorker, type WorkerLike } from './engine';
import type { Calls, Edit, Pasted, Place, Standing, Tab } from './protocol';

/** Why something did not happen: the words of `Refused` (`live_edit.md`), and those of this page. */
export type Problem =
  | { why: 'gone' | 'changed' | 'old' | 'tooLarge' | 'readOnly' | 'lost' | 'notCopied' }
  /** In the engine's own words. */
  | { why: 'impossible'; reason: string };

export interface SheetOptions extends LiveOptions {
  /** Tests run the engine in their own process. */
  worker?: () => WorkerLike;
}

export function problemOf(code: string): Problem | null {
  const reason = /^impossible: ([\s\S]*)$/.exec(code)?.[1];
  if (reason !== undefined) return { why: 'impossible', reason };
  return code === 'gone' || code === 'changed' || code === 'old' ? { why: code } : null;
}

/**
 * A workbook that several people edit at once (`live_edit.md`, "A workbook"). The Worker holds the copy and makes the
 * edits; here is only what goes between it and the room.
 */
export class LiveSheet extends LiveConnection {
  tabs = $state.raw<Tab[]>([]);
  waiting = $state(0);
  canUndo = $state(false);
  canRedo = $state(false);
  problem = $state.raw<Problem | null>(null);
  /** Counts what has come from the room: places seen in one version may be others in the next. */
  version = 0;
  /** Somebody, this person too, has changed the workbook. */
  onchange: () => void = () => undefined;

  private engine: Engine;
  private open = $state(false);
  /** The copy has everything the room said on joining. */
  private current = false;
  private undos = 0;
  /** Engines that broke since the last one that opened the file. */
  private broken = 0;

  constructor(protected override readonly options: SheetOptions) {
    super(options);
    this.engine = this.startEngine();
    this.connect();
  }

  get shown() {
    return this.open;
  }

  override close() {
    super.close();
    this.engine.close();
  }

  /** Asks the Worker. Rejects when the engine cannot do it, as for a sheet that is not there any more. */
  ask<Name extends keyof Calls>(
    name: Name,
    ...args: Parameters<Calls[Name]>
  ): Promise<ReturnType<Calls[Name]>> {
    return this.engine.call(name, ...args);
  }

  /** `version`: what the person saw when making it. True when it is made. */
  edit(version: number, edit: Edit): Promise<boolean> {
    return this.make(this.ask('edit', version, edit));
  }

  paste(version: number, pasted: Pasted): Promise<boolean> {
    return this.make(this.ask('paste', version, pasted));
  }

  clear(version: number, place: Place): Promise<boolean> {
    return this.make(this.ask('clear', version, place));
  }

  /** The room can only undo what it has confirmed, so it waits for that. */
  undo() {
    this.undos += 1;
    this.undoNext();
  }

  redo(): Promise<boolean> {
    return this.make(this.ask('redo'));
  }

  private async make(answer: Promise<string | null>): Promise<boolean> {
    try {
      const refused = await answer;
      if (refused !== null) {
        this.problem = problemOf(refused);
        return false;
      }
    } catch (cause) {
      this.problem = { why: 'impossible', reason: String(cause) };
      return false;
    }
    this.problem = null;
    this.onchange();
    void this.sendNext();
    return true;
  }

  private undoNext() {
    if (this.undos === 0 || this.waiting > 0 || !this.current) return;
    this.undos -= 1;
    void this.ask('undo').then((asked) => {
      if (asked) void this.sendNext();
      else this.undos = 0;
    });
  }

  private startEngine(): Engine {
    const start = this.options.worker ?? startWorker;
    const engine: Engine = new Engine(
      start(),
      (standing) => this.stands(standing),
      (cause) => {
        if (engine === this.engine) this.engineBroke(cause);
      },
    );
    return engine;
  }

  private stands({ version, settled, canUndo, canRedo, givenUp, tabs }: Standing) {
    this.version = version;
    this.waiting = settled ? 0 : 1;
    this.canUndo = canUndo;
    this.canRedo = canRedo;
    if (JSON.stringify(tabs) !== JSON.stringify(this.tabs)) this.tabs = tabs;
    if (givenUp > 0) this.problem = { why: 'gone' };
  }

  private engineBroke(cause: unknown) {
    console.error('The spreadsheet engine stopped.', cause);
    this.broken += 1;
    this.engine.close();
    if (this.broken > 1) return this.end('Failed');
    const lost = this.waiting > 0;
    this.engine = this.startEngine();
    this.startOver();
    if (lost) this.problem = { why: 'lost' };
  }

  /** The room's own workbook, fetched anew. */
  private startOver() {
    this.forgetCopy();
    this.lost(true);
  }

  protected seen(): Uint8Array | Promise<Uint8Array> {
    this.current = false;
    return this.open ? this.ask('seen') : new Uint8Array();
  }

  protected entered() {
    // `State` brings all there is.
  }

  protected sendAgain() {
    // After `State`, which tells what has arrived.
  }

  protected take(frame: ContentFrame) {
    void this.taken(frame).catch((cause: unknown) => {
      console.error('The page could not follow the room.', cause);
      if (!this.stopped && frame.type === 'state') this.end('Failed');
    });
  }

  private async taken(frame: ContentFrame) {
    switch (frame.type) {
      case 'state': {
        if (this.open) {
          if (!(await this.ask('missed', frame.update))) return this.fellApart();
        } else {
          await this.ask('open', frame.update);
          this.open = true;
          this.broken = 0;
        }
        this.current = true;
        break;
      }
      case 'changed':
        if (!(await this.ask('follow', frame.update))) return this.fellApart();
        break;
      case 'confirmed':
        if (!(await this.ask('confirmed'))) return this.fellApart();
        break;
      case 'refused':
        if (!(await this.ask('refused'))) return this.fellApart();
        this.problem = problemOf(frame.why);
        break;
    }
    this.onchange();
    await this.sendNext();
  }

  private fellApart() {
    console.warn('This copy of the workbook is not the room’s any more; it is fetched again.');
    if (this.waiting > 0) this.problem = { why: 'lost' };
    this.startOver();
  }

  private async sendNext() {
    if (!this.joined || !this.current) return;
    if (this.waiting === 0) return this.undoNext();
    const update = await this.ask('next');
    // Without a room now, joining the next one sends it again.
    if (update === null || !this.joined) return;
    if (update.length <= MOST_BYTES) return this.sendEdit(this.nextNumber(), update);
    await this.ask('refused');
    this.problem = { why: 'tooLarge' };
    this.onchange();
    await this.sendNext();
  }

  protected async leftover() {
    return new Blob([(await this.ask('save')) as Uint8Array<ArrayBuffer>]);
  }

  protected takeBack(why: 'TooLarge' | 'ReadOnly') {
    this.problem = { why: why === 'ReadOnly' ? 'readOnly' : 'tooLarge' };
    this.startOver();
  }

  protected dropCopy() {
    if (this.open) void this.ask('close');
    this.open = false;
    this.current = false;
    this.waiting = 0;
    this.undos = 0;
    this.canUndo = this.canRedo = false;
  }
}
