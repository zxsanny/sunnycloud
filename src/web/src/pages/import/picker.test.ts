import { describe, expect, it } from 'vitest';
import {
  isTicked,
  parentOf,
  startBlocked,
  startBody,
  stepBack,
  stepIn,
  toggle,
  type Choices,
} from './picker';

const WORK = { id: 'w1', name: 'Work' };
const Y2024 = { id: 'y24', name: '2024' };
const PHOTOS = { id: 'p1', name: 'Photos' };

function choices(over: Partial<Choices> = {}): Choices {
  return { mode: 'whole', ticked: [], includeShared: false, target: 'Google Drive', ...over };
}

describe('the folder trail', () => {
  it('steps into folders and back, and asks for the last folder of the trail', () => {
    // Arrange
    const top: never[] = [];

    // Act
    const inside = stepIn(stepIn(top, WORK), Y2024);
    const backOne = stepBack(inside, 0);
    const backTop = stepBack(inside, -1);

    // Assert
    expect([parentOf(top), parentOf(inside), parentOf(backOne), parentOf(backTop)]).toEqual([
      undefined,
      'y24',
      'w1',
      undefined,
    ]);
    expect(inside).toEqual([WORK, Y2024]);
  });
});

describe('ticking folders', () => {
  it('ticks and unticks a folder and keeps the order of the others', () => {
    // Arrange
    const ticked = toggle(toggle(toggle([], WORK), PHOTOS), Y2024);

    // Act
    const unticked = toggle(ticked, PHOTOS);

    // Assert
    expect(ticked).toEqual([WORK, PHOTOS, Y2024]);
    expect(unticked).toEqual([WORK, Y2024]);
    expect([isTicked(unticked, PHOTOS), isTicked(unticked, WORK)]).toEqual([false, true]);
  });
});

describe('the start body', () => {
  it('sends no folders for the whole Drive, even with folders ticked before', () => {
    // Arrange
    const whole = choices({ ticked: [WORK] });

    // Act
    const body = startBody(whole);

    // Assert
    expect(body).toEqual({ target: 'Google Drive', include_shared: false, keep_in_sync: true });
  });

  it('sends the ticked ids for chosen folders, with the trimmed target and the shared switch', () => {
    // Arrange
    const chosen = choices({
      mode: 'chosen',
      ticked: [WORK, PHOTOS],
      includeShared: true,
      target: '  Imports/Drive ',
    });

    // Act
    const body = startBody(chosen);

    // Assert
    expect(body).toEqual({
      target: 'Imports/Drive',
      folders: ['w1', 'p1'],
      include_shared: true,
      keep_in_sync: true,
    });
  });

  it('blocks Start for chosen folders with none ticked, and for an empty target', () => {
    // Arrange
    const cases = [
      choices(),
      choices({ mode: 'chosen' }),
      choices({ mode: 'chosen', ticked: [WORK] }),
      choices({ target: '  ' }),
    ];

    // Act
    const blocked = cases.map(startBlocked);

    // Assert
    expect(blocked).toEqual([
      undefined,
      'Tick at least one folder.',
      undefined,
      'Name a folder to copy into.',
    ]);
  });
});
