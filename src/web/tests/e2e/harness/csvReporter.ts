import { writeFileSync } from 'node:fs';
import { join, relative } from 'node:path';
import type {
  FullResult,
  Reporter,
  TestCase,
  TestError,
  TestResult,
} from '@playwright/test/reporter';
import {
  csvLine,
  NOT_RUN_COLUMNS,
  notRunOf,
  oneLine,
  REPORT_COLUMNS,
  summaryLines,
} from '../safari/results.mjs';
import { settings } from './env';

const HEARTBEAT_MS = 30_000;
const STALLED_MS = 120_000;

interface Row {
  id: string;
  name: string;
  ms: number;
  result: 'PASS' | 'FAIL' | 'SKIP';
  message: string;
}

/**
 * The shared report of the black-box harness (tests/README.md "Reports") for the web suites: `report.csv`,
 * `not-run.csv` and `metrics.json` in E2E_RESULTS_DIR, with the consumer's columns and NOT-RUN rule. A skip whose
 * reason is `NOT-RUN(<code>): <reason>` is SKIP with that message; any other skip is counted apart. Attachments named
 * `measurement` (JSON) go to `metrics.json` under `measurements`, by test id.
 *
 * It also prints a heartbeat every 30 s (elapsed time, the running test, time since its last step) and, after two
 * minutes without a step, prints STALLED and interrupts the run (environment.md, timeouts).
 */
export default class CsvReporter implements Reporter {
  private readonly rows: Row[] = [];
  private readonly measurements: Record<string, unknown[]> = {};
  private readonly started = Date.now();
  private lastActivity = Date.now();
  private running = '';
  private heartbeat: NodeJS.Timeout | null = null;
  private rootDir = '';

  onBegin(config: { rootDir: string }): void {
    this.rootDir = config.rootDir;
    this.heartbeat = setInterval(() => this.beat(), HEARTBEAT_MS);
    this.heartbeat.unref();
  }

  onTestBegin(test: TestCase): void {
    this.running = test.title;
    this.touch();
  }

  onStepBegin(): void {
    this.touch();
  }

  onStepEnd(): void {
    this.touch();
  }

  onStdOut(): void {
    this.touch();
  }

  onTestEnd(test: TestCase, result: TestResult): void {
    this.touch();
    this.running = '';
    const id = `${relative(this.rootDir, test.location.file)}::${test.title} [${test.parent.project()?.name ?? '?'}]`;
    const base = { id, name: test.title, ms: Math.round(result.duration) };
    if (result.status === 'passed') {
      this.rows.push({ ...base, result: 'PASS', message: '' });
    } else if (result.status === 'skipped') {
      const reason =
        test.annotations.find((a) => a.type === 'skip')?.description ??
        'did not run: an earlier test of its serial group failed';
      this.rows.push({ ...base, result: 'SKIP', message: oneLine(reason) });
    } else {
      const message =
        result.errors.map((e) => e.message ?? String(e.value)).join(' | ') || result.status;
      this.rows.push({ ...base, result: 'FAIL', message: oneLine(stripAnsi(message)) });
    }
    for (const attachment of result.attachments) {
      if (attachment.name !== 'measurement' || !attachment.body) continue;
      (this.measurements[id] ??= []).push(JSON.parse(attachment.body.toString('utf8')));
    }
  }

  /** An error outside a test (the global setup or teardown, a file that does not load) is a FAIL row. */
  onError(error: TestError): void {
    this.touch();
    const where = error.location ? relative(this.rootDir, error.location.file) : 'harness';
    const message = oneLine(stripAnsi(error.message ?? String(error.value)));
    this.rows.push({
      id: `${where}::run error`,
      name: 'run error (global setup, teardown or load)',
      ms: 0,
      result: 'FAIL',
      message,
    });
  }

  onEnd(result: FullResult): void {
    if (this.heartbeat) clearInterval(this.heartbeat);
    const dir = settings.resultsDir;
    const report = [
      csvLine(REPORT_COLUMNS),
      ...this.rows.map((r) => csvLine([r.id, r.name, r.ms, r.result, r.message])),
    ];
    writeFileSync(join(dir, 'report.csv'), report.join('\n') + '\n');
    const notRun = this.rows.flatMap((r) => {
      const parsed = notRunOf(r.message);
      return r.result === 'SKIP' && parsed ? [csvLine([r.id, parsed.code, parsed.reason])] : [];
    });
    writeFileSync(
      join(dir, 'not-run.csv'),
      [csvLine(NOT_RUN_COLUMNS), ...notRun].join('\n') + '\n',
    );
    const counts = { PASS: 0, FAIL: 0, SKIP: 0 };
    for (const r of this.rows) counts[r.result] += 1;
    const metrics = {
      profile: 'web',
      status: result.status,
      duration_ms: Date.now() - this.started,
      counts,
      skip_without_not_run_code: this.rows.filter(
        (r) => r.result === 'SKIP' && !notRunOf(r.message),
      ).length,
      measurements: this.measurements,
    };
    writeFileSync(join(dir, 'metrics.json'), JSON.stringify(metrics, null, 2) + '\n');
    for (const line of summaryLines(this.rows)) console.log(line);
    console.log(`report: ${join(dir, 'report.csv')}`);
  }

  private touch(): void {
    this.lastActivity = Date.now();
  }

  private beat(): void {
    const quiet = Date.now() - this.lastActivity;
    const elapsed = Math.round((Date.now() - this.started) / 1000);
    const state = quiet >= STALLED_MS ? 'STALLED' : quiet >= HEARTBEAT_MS ? 'QUIET' : 'PROGRESSING';
    console.log(
      `[web heartbeat] ${elapsed}s ${state} running="${this.running}" last step ${Math.round(quiet / 1000)}s ago`,
    );
    if (state === 'STALLED') {
      console.log('[web heartbeat] STALLED: no step for 2 minutes, interrupting the run');
      process.kill(process.pid, 'SIGINT');
    }
  }
}

function stripAnsi(text: string): string {
  // eslint-disable-next-line no-control-regex
  return text.replace(/\u001b\[[0-9;]*m/g, '');
}
