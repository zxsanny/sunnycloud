import { describe, expect, it } from 'vitest';
import { itemWindow, MAX_RENDERED, nearEnd, ROW_HEIGHT } from './virtualWindow';

const list = (scrolled: number, viewport = 900, total = 10_000) =>
  itemWindow({ scrolled, viewport, total, lineHeight: ROW_HEIGHT, perLine: 1 });

describe('the virtual list window', () => {
  it('never renders more than 200 rows of a 10,000-entry folder, at any scroll position', () => {
    // Arrange
    const positions = Array.from({ length: 2_000 }, (_, i) => i * 260);

    // Act
    const windows = positions.map((px) => list(px));

    // Assert
    for (const w of windows) expect(w.end - w.start).toBeLessThanOrEqual(MAX_RENDERED);
  });

  it('caps the rows at 200 even for a viewport taller than 200 rows', () => {
    // Act
    const w = list(0, 100_000);

    // Assert
    expect(w.end - w.start).toBe(MAX_RENDERED);
  });

  it('keeps the full height: the spaces and the rendered rows add up to every row', () => {
    // Arrange
    const positions = [0, 1, 51, 52, 5_000, 260_000, 519_000, 520_000, 600_000];

    // Act
    const windows = positions.map((px) => list(px));

    // Assert
    for (const w of windows)
      expect(w.before + (w.end - w.start) * ROW_HEIGHT + w.after).toBe(10_000 * ROW_HEIGHT);
  });

  it('covers the visible rows and every row once over a scroll from top to end', () => {
    // Arrange
    const seen = new Set<number>();

    // Act
    for (let px = 0; px <= 10_000 * ROW_HEIGHT; px += 900) {
      const w = list(px);
      const firstVisible = Math.floor(px / ROW_HEIGHT);
      expect(w.start).toBeLessThanOrEqual(Math.min(firstVisible, 10_000 - 1));
      expect(w.end).toBeGreaterThanOrEqual(Math.min(10_000, firstVisible + 900 / ROW_HEIGHT));
      for (let i = w.start; i < w.end; i += 1) seen.add(i);
    }

    // Assert
    expect(seen.size).toBe(10_000);
  });

  it('renders a short folder whole', () => {
    // Act
    const w = list(0, 900, 7);

    // Assert
    expect(w).toEqual({ start: 0, end: 7, before: 0, after: 0 });
  });

  it('renders nothing for an empty folder', () => {
    // Act
    const w = list(400, 900, 0);

    // Assert
    expect(w).toEqual({ start: 0, end: 0, before: 0, after: 0 });
  });

  it('counts the grid in lines of tiles and stays under 200 tiles', () => {
    // Act
    const w = itemWindow({
      scrolled: 50_000,
      viewport: 4_000,
      total: 10_000,
      lineHeight: 200,
      perLine: 6,
    });

    // Assert
    expect(w.start % 6).toBe(0);
    expect(w.end - w.start).toBeLessThanOrEqual(MAX_RENDERED);
    expect(w.before).toBe((w.start / 6) * 200);
  });

  it('asks for the next page only when the window reaches the last loaded rows', () => {
    // Arrange
    const loaded = 200;

    // Act
    const early = nearEnd(list(0, 900, loaded + 3), loaded, 1);
    const late = nearEnd(list((loaded - 20) * ROW_HEIGHT, 900, loaded + 3), loaded, 1);

    // Assert
    expect(early).toBe(false);
    expect(late).toBe(true);
  });
});
