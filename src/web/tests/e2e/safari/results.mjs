// The shared report's rows (tests/README.md "Reports"; the consumer's tests/consumer/e2e_report.py) for the web suites
// and the Safari runner: the columns, the CSV quoting, the NOT-RUN rule, the end-of-run summary, and how a Safari run
// maps to a row. Plain ESM so the Safari runner starts with plain `node` on the owner Mac.

export const REPORT_COLUMNS = [
  'Test ID',
  'Test Name',
  'Execution Time (ms)',
  'Result',
  'Error Message',
];
export const NOT_RUN_COLUMNS = ['Test ID', 'Code', 'Reason'];
const NOT_RUN = /^NOT-RUN\(([A-Za-z0-9][A-Za-z0-9_-]*)\): (.+)$/s;
const MAX_MESSAGE_CHARS = 500;

/** One CSV line, quoted as Python's csv module writes it (a field with a comma, quote or line break is quoted). */
export function csvLine(fields) {
  return fields
    .map((field) => {
      const text = String(field);
      return /[",\r\n]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text;
    })
    .join(',');
}

/** A message on one line, at most 500 characters. */
export function oneLine(text) {
  const collapsed = String(text)
    .split(/\r?\n/)
    .map((part) => part.trim())
    .filter(Boolean)
    .join(' | ');
  return collapsed.length <= MAX_MESSAGE_CHARS
    ? collapsed
    : `${collapsed.slice(0, MAX_MESSAGE_CHARS - 3)}...`;
}

/** `{ code, reason }` of a `NOT-RUN(<code>): <reason>` message, else null. */
export function notRunOf(message) {
  const match = NOT_RUN.exec(message ?? '');
  return match ? { code: match[1], reason: match[2] } : null;
}

/** `PASS=n FAIL=n NOT-RUN=n`, then one `NOT-RUN(<code>): n` line per code. */
export function summaryLines(rows) {
  const counts = { PASS: 0, FAIL: 0 };
  const codes = new Map();
  for (const row of rows) {
    if (row.result in counts) counts[row.result] += 1;
    const parsed = row.result === 'SKIP' ? notRunOf(row.message) : null;
    if (parsed) codes.set(parsed.code, (codes.get(parsed.code) ?? 0) + 1);
  }
  const notRun = [...codes.values()].reduce((sum, n) => sum + n, 0);
  return [
    `PASS=${counts.PASS} FAIL=${counts.FAIL} NOT-RUN=${notRun}`,
    ...[...codes.entries()].sort().map(([code, n]) => `NOT-RUN(${code}): ${n}`),
  ];
}

/**
 * The row of one Safari case (AC-4). `host` is what the runner found: `{ mac: boolean, safaridriver: string | null }`.
 * `outcome` is `null` when the case did not start, else `{ passed: boolean, error?: string, ms: number }`.
 * Only a missing Mac or `safaridriver` is NOT-RUN(HW-DEVICE); a case that started and did not pass is FAIL, also when
 * the stack or the driver failed under it, so nothing that did not pass on Safari can look like a pass.
 */
export function mapSafariResult(id, name, host, outcome) {
  if (!host.mac || !host.safaridriver) {
    const missing = !host.mac
      ? 'no Mac (H-MAC): this host is not macOS'
      : 'safaridriver is not on this Mac';
    return {
      id,
      name,
      ms: 0,
      result: 'SKIP',
      message: `NOT-RUN(HW-DEVICE): ${missing}; Safari runs only there`,
    };
  }
  if (outcome === null) {
    return { id, name, ms: 0, result: 'FAIL', message: 'the case did not start on the Mac' };
  }
  if (outcome.passed) return { id, name, ms: Math.round(outcome.ms), result: 'PASS', message: '' };
  return {
    id,
    name,
    ms: Math.round(outcome.ms),
    result: 'FAIL',
    message: oneLine(outcome.error ?? 'failed without a message'),
  };
}
