import { describe, expect, it } from 'vitest';
import { gridWindow, lineStep, topOf, type GridParts } from './gridLayout';
import { MAX_RENDERED } from './virtualWindow';

const parts = (folders: number, files: number): GridParts => ({
  folders: { count: folders, perLine: 3, lineHeight: 60 },
  files: { count: files, perLine: 5, lineHeight: 200 },
  between: 12,
});

describe('the photo grid with folders above files', () => {
  it('keeps the full height and never renders more than 200 tiles, at any scroll position', () => {
    // Arrange
    const grid = parts(1_000, 3_000);
    const height = 334 * 60 + 600 * 200;

    // Act
    const windows = Array.from({ length: 800 }, (_, i) => gridWindow(grid, i * 190, 900));

    // Assert
    for (const { folders, files } of windows) {
      expect(folders.end - folders.start + files.end - files.start).toBeLessThanOrEqual(
        MAX_RENDERED,
      );
      const rendered =
        Math.ceil((folders.end - folders.start) / 3) * 60 +
        Math.ceil((files.end - files.start) / 5) * 200;
      expect(folders.before + folders.after + files.before + files.after + rendered).toBe(height);
    }
  });

  it('renders every tile that is in sight', () => {
    // Arrange
    const grid = parts(100, 500);

    for (let scrolled = 0; scrolled < 34 * 60 + 12 + 100 * 200; scrolled += 170) {
      // Act
      const { folders, files } = gridWindow(grid, scrolled, 900);

      // Assert
      for (let index = 0; index < 600; index += 1) {
        const top = topOf(grid, index);
        if (top + 48 < scrolled || top > scrolled + 900) continue;
        const shown =
          index < 100
            ? index >= folders.start && index < folders.end
            : index - 100 >= files.start && index - 100 < files.end;
        expect(shown, `tile ${index} at ${scrolled}`).toBe(true);
      }
    }
  });

  it.each([
    ['down a line of folders', 0, true, 3],
    ['down to the last folder when nothing is right below', 2, true, 4],
    ['down from the last folders to the file below', 4, true, 7],
    ['down a line of files', 5, true, 10],
    ['up from the first files to the folder above', 5, false, 3],
    ['up to the last folder when nothing is right above', 9, false, 4],
    ['up a line of files', 12, false, 7],
  ])('moves %s', (_, from, down, to) => {
    // Arrange: folders 0-2 and 3-4, files 5-9 and 10-14.
    const grid = parts(5, 10);

    // Act
    const step = lineStep(grid, from, down);

    // Assert
    expect(from + (down ? step : -step)).toBe(to);
  });
});
