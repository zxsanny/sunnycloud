import { describe, expect, it } from 'vitest';
import { csvLine, mapSafariResult, notRunOf, summaryLines } from './results.mjs';

const MAC = { mac: true, safaridriver: '/usr/bin/safaridriver' };

describe('mapSafariResult (AZ-3950 AC-4)', () => {
  it('mapSafariResult_passedOnTheMac_isPass', () => {
    // Arrange
    const outcome = { passed: true, ms: 1234.4 };

    // Act
    const row = mapSafariResult('safari::smoke', 'smoke', MAC, outcome);

    // Assert
    expect(row).toEqual({
      id: 'safari::smoke',
      name: 'smoke',
      ms: 1234,
      result: 'PASS',
      message: '',
    });
  });

  it('mapSafariResult_failedOnTheMac_isFailWithTheError', () => {
    // Arrange
    const outcome = { passed: false, ms: 10, error: 'no row\nnamed x' };

    // Act
    const row = mapSafariResult('safari::smoke', 'smoke', MAC, outcome);

    // Assert
    expect([row.result, row.message]).toEqual(['FAIL', 'no row | named x']);
  });

  it('mapSafariResult_caseDidNotStartOnTheMac_isFailNotNotRun', () => {
    // Act
    const row = mapSafariResult('safari::smoke', 'smoke', MAC, null);

    // Assert
    expect(row.result).toBe('FAIL');
    expect(notRunOf(row.message)).toBeNull();
  });

  it.each([
    ['not macOS', { mac: false, safaridriver: null }],
    ['no safaridriver', { mac: true, safaridriver: null }],
  ])('mapSafariResult_%s_isNotRunHwDevice', (_label, host) => {
    // Act
    const row = mapSafariResult('safari::smoke', 'smoke', host, { passed: true, ms: 1 });

    // Assert
    expect(row.result).toBe('SKIP');
    expect(notRunOf(row.message)?.code).toBe('HW-DEVICE');
  });
});

describe('report helpers', () => {
  it('csvLine_fieldWithCommaOrQuote_isQuoted', () => {
    // Act
    const line = csvLine(['a', 'b,c', 'say "x"', 3]);

    // Assert
    expect(line).toBe('a,"b,c","say ""x""",3');
  });

  it('summaryLines_mixedRows_countsPassFailAndNotRunPerCode', () => {
    // Arrange
    const rows = [
      { result: 'PASS', message: '' },
      { result: 'FAIL', message: 'x' },
      { result: 'SKIP', message: 'NOT-RUN(HW-DEVICE): no Mac' },
      { result: 'SKIP', message: 'plain skip' },
    ];

    // Act
    const lines = summaryLines(rows);

    // Assert
    expect(lines).toEqual(['PASS=1 FAIL=1 NOT-RUN=1', 'NOT-RUN(HW-DEVICE): 1']);
  });
});
