import { readdirSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { gunzipSync } from 'node:zlib';
import type { CDPSession, Page } from '@playwright/test';

/**
 * Heap samples per engine (16 tests.md: heap numbers per engine; AC-50, AC-51 judge them per engine). Each sample names
 * its source, because the sources measure different things:
 * - Chromium: CDP `Performance.getMetrics` `JSHeapUsedSize` of the page.
 * - Firefox: the memory report of every Firefox process (signal SIGRTMIN to the parent, which writes
 *   `unified-memory-report-<time>-<pid>.json.gz` to the temp folder), summed over `explicit/` of window objects,
 *   workers and `js-non-window` (the method of spike AZ-3931).
 * - Safari: `vmmap` footprint on the Mac (weak evidence), in the Safari runner (`safari/run-safari.mjs`).
 */
export interface HeapSample {
  atMs: number;
  bytes: number;
  source: string;
}

const SIGRTMIN = 34; // glibc: 32 and 33 are taken by the thread library; Firefox registers SIGRTMIN and SIGRTMIN + 1
const REPORT_WAIT_MS = 30_000;
const FIREFOX_JS = /^explicit\/(window-objects|workers|js-non-window)\//;

export interface HeapSource {
  readonly source: string;
  sample(): Promise<number>;
  /** A full garbage collection, so released memory shows in the next sample. */
  collectGarbage(): Promise<void>;
}

export async function heapSource(page: Page, engine: string): Promise<HeapSource | null> {
  if (engine === 'chromium') return ChromiumHeap.open(page);
  if (engine === 'firefox') return new FirefoxHeap(firefoxParentPid());
  return null;
}

class ChromiumHeap implements HeapSource {
  readonly source = 'chromium CDP Performance.getMetrics JSHeapUsedSize';
  private constructor(private readonly cdp: CDPSession) {}

  static async open(page: Page): Promise<ChromiumHeap> {
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Performance.enable');
    return new ChromiumHeap(cdp);
  }

  async sample(): Promise<number> {
    const { metrics } = await this.cdp.send('Performance.getMetrics');
    const used = metrics.find((m) => m.name === 'JSHeapUsedSize');
    if (!used) throw new Error('Performance.getMetrics has no JSHeapUsedSize');
    return used.value;
  }

  async collectGarbage(): Promise<void> {
    await this.cdp.send('HeapProfiler.collectGarbage');
  }
}

class FirefoxHeap implements HeapSource {
  readonly source = 'firefox memory report explicit/{window-objects,workers,js-non-window}';
  /** One report at a time: two signals close together would both see the other's new file as their own. */
  private queue: Promise<unknown> = Promise.resolve();
  constructor(private readonly pid: number) {}

  sample(): Promise<number> {
    return this.serial(() => this.report(SIGRTMIN));
  }

  /** SIGRTMIN + 1: Firefox minimizes memory (GC and CC in every process), then writes a report. */
  async collectGarbage(): Promise<void> {
    await this.serial(() => this.report(SIGRTMIN + 1));
  }

  private serial<T>(run: () => Promise<T>): Promise<T> {
    const next = this.queue.then(run, run);
    this.queue = next.catch((error: unknown) => error);
    return next;
  }

  private async report(signal: number): Promise<number> {
    const dir = tmpdir();
    const before = new Set(reportFiles(dir, this.pid));
    process.kill(this.pid, signal);
    const deadline = Date.now() + REPORT_WAIT_MS;
    for (;;) {
      const fresh = reportFiles(dir, this.pid).find((name) => !before.has(name));
      const bytes = fresh === undefined ? null : readReport(join(dir, fresh));
      if (bytes !== null && fresh !== undefined) {
        rmSync(join(dir, fresh));
        return bytes;
      }
      if (Date.now() > deadline)
        throw new Error(`Firefox ${this.pid} wrote no memory report within ${REPORT_WAIT_MS} ms`);
      await new Promise((resolve) => setTimeout(resolve, 100));
    }
  }
}

/** Finished reports only: Firefox writes `incomplete-…` and renames it when done, so that name can vanish mid-read. */
function reportFiles(dir: string, pid: number): string[] {
  return readdirSync(dir).filter(
    (name) =>
      !name.startsWith('incomplete-') &&
      name.includes('memory-report-') &&
      name.includes(`-${pid}.json`),
  );
}

/** The summed bytes of a finished report; `null` while Firefox is still writing it (the gzip stream is incomplete). */
function readReport(path: string): number | null {
  let text: string;
  try {
    text = gunzipSync(readFileSync(path)).toString('utf8');
  } catch (error) {
    if ((error as { code?: string }).code === 'Z_BUF_ERROR') return null;
    throw error;
  }
  const report = JSON.parse(text) as { reports: { path: string; units: number; amount: number }[] };
  return report.reports
    .filter((r) => r.units === 0 && FIREFOX_JS.test(r.path))
    .reduce((sum, r) => sum + r.amount, 0);
}

/** The Firefox parent process this worker started (its descendant, not a `-contentproc` child). */
function firefoxParentPid(): number {
  const procs = readdirSync('/proc')
    .filter((name) => /^\d+$/.test(name))
    .map((name) => processInfo(Number(name)))
    .filter((info): info is ProcessInfo => info !== null);
  const byPid = new Map(procs.map((p) => [p.pid, p]));
  const mine = (pid: number): boolean => {
    for (let at = byPid.get(pid); at; at = byPid.get(at.ppid))
      if (at.ppid === process.pid) return true;
    return false;
  };
  const parents = procs.filter(
    (p) => p.argv0.endsWith('/firefox') && !p.contentProcess && mine(p.pid),
  );
  if (parents.length !== 1)
    throw new Error(
      `expected one Firefox parent process of worker ${process.pid}, found ${parents.length}`,
    );
  return (parents[0] as ProcessInfo).pid;
}

interface ProcessInfo {
  pid: number;
  ppid: number;
  argv0: string;
  contentProcess: boolean;
}

function processInfo(pid: number): ProcessInfo | null {
  let stat: string;
  let cmdline: string[];
  try {
    stat = readFileSync(`/proc/${pid}/stat`, 'utf8');
    cmdline = readFileSync(`/proc/${pid}/cmdline`, 'utf8').split('\0');
  } catch (error) {
    // A process that ended between the listing and the read.
    if (
      (error as { code?: string }).code === 'ENOENT' ||
      (error as { code?: string }).code === 'ESRCH'
    )
      return null;
    throw error;
  }
  const ppid = Number(stat.slice(stat.lastIndexOf(')') + 2).split(' ')[1]);
  return { pid, ppid, argv0: cmdline[0] ?? '', contentProcess: cmdline.includes('-contentproc') };
}

/** Samples `source` every `intervalMs` until `stop()`; the samples carry their source and time since `start`. */
export class HeapSampler {
  readonly samples: HeapSample[] = [];
  private timer: NodeJS.Timeout | null = null;
  private running: Promise<void> = Promise.resolve();
  private readonly started = Date.now();
  private failure: unknown = null;

  constructor(
    readonly source: HeapSource,
    private readonly intervalMs: number,
  ) {}

  start(): void {
    const tick = () => {
      this.running = this.running
        .then(async () => {
          await this.take();
        })
        .catch((error: unknown) => {
          this.failure = error;
        });
    };
    tick();
    this.timer = setInterval(tick, this.intervalMs);
  }

  /** A full collection, queued behind the sample in progress (never beside it). */
  collectGarbage(): Promise<void> {
    const run = this.running.then(() => this.source.collectGarbage());
    this.running = run.catch((error: unknown) => {
      this.failure = error;
    });
    return run;
  }

  /** One sample now, outside the schedule (after a forced collection, for example). */
  async take(): Promise<HeapSample> {
    const sample = {
      atMs: Date.now() - this.started,
      bytes: await this.source.sample(),
      source: this.source.source,
    };
    this.samples.push(sample);
    return sample;
  }

  async stop(): Promise<void> {
    if (this.timer) clearInterval(this.timer);
    await this.running;
    if (this.failure) throw this.failure;
  }

  /** Throws the error of a scheduled sample, if one failed. */
  check(): void {
    if (this.failure) throw this.failure;
  }
}
