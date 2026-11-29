import { render, screen } from '@testing-library/svelte';
import userEvent from '@testing-library/user-event';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { modalDialog } from './dialog';
import ModalHarness from './fixtures/ModalHarness.svelte';

async function openModal() {
  const user = userEvent.setup();
  render(ModalHarness);
  await user.click(screen.getByRole('button', { name: 'Rename…' }));
  return user;
}

describe('the modal (AC-6)', () => {
  it('opens as a labelled modal dialog of the chosen width with the focus on its close button', async () => {
    // Act
    await openModal();

    // Assert
    const dialog = screen.getByRole('dialog', { name: 'Rename photo.jpg' });
    expect(dialog).toHaveAttribute('aria-modal', 'true');
    expect(dialog).toHaveClass('max-w-[560px]');
    expect(screen.getByRole('button', { name: 'Close' })).toHaveFocus();
  });

  it('keeps Tab inside: from the last control it wraps to the first', async () => {
    // Arrange
    const user = await openModal();
    screen.getByRole('button', { name: 'Save' }).focus();

    // Act
    await user.tab();

    // Assert
    expect(screen.getByRole('button', { name: 'Close' })).toHaveFocus();
  });

  it('keeps Shift+Tab inside: from the first control it wraps to the last, skipping disabled ones', async () => {
    // Arrange
    const user = await openModal();

    // Act
    await user.tab({ shift: true });

    // Assert
    expect(screen.getByRole('button', { name: 'Save' })).toHaveFocus();
  });

  it('walks every control in order without leaving the dialog', async () => {
    // Arrange
    const user = await openModal();
    const dialog = screen.getByRole('dialog');

    // Act
    const visited: string[] = [];
    for (let step = 0; step < 4; step += 1) {
      await user.tab();
      const at = document.activeElement as HTMLElement;
      visited.push(at.getAttribute('aria-label') ?? (at.textContent?.trim() || at.tagName));
      expect(dialog).toContainElement(document.activeElement as HTMLElement);
    }

    // Assert
    expect(visited).toEqual(['INPUT', 'Save', 'Close', 'INPUT']);
  });

  it('closes on Escape and gives the focus back to the button that opened it', async () => {
    // Arrange
    const user = await openModal();

    // Act
    await user.keyboard('{Escape}');

    // Assert
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(screen.getByRole('button', { name: 'Rename…' })).toHaveFocus();
  });

  it('closes with its close button', async () => {
    // Arrange
    const user = await openModal();

    // Act
    await user.click(screen.getByRole('button', { name: 'Close' }));

    // Assert
    expect(screen.queryByRole('dialog')).toBeNull();
  });
});

describe('the modal after a click on the scrim (AC-6)', () => {
  it('keeps Tab inside and still closes on Escape once the focus fell to the page body', async () => {
    // Arrange
    const user = await openModal();
    const scrim = screen.getByRole('dialog').parentElement as HTMLElement;
    await user.click(scrim);
    expect(document.activeElement).toBe(document.body);

    // Act
    await user.tab();

    // Assert
    expect(screen.getByRole('dialog')).toContainElement(document.activeElement as HTMLElement);

    // Act
    (document.activeElement as HTMLElement).blur();
    await user.keyboard('{Escape}');

    // Assert
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('pulls focus that lands behind the dialog back inside', async () => {
    // Arrange
    await openModal();

    // Act
    screen.getByRole('button', { name: 'Rename…' }).focus();

    // Assert
    expect(screen.getByRole('dialog')).toContainElement(document.activeElement as HTMLElement);
  });
});

describe('no modal on a modal', () => {
  afterEach(() => vi.restoreAllMocks());

  it('reports a second modal as an error but never throws, and the newest one holds the focus', () => {
    // Arrange
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const first = document.createElement('div');
    const second = document.createElement('div');
    second.innerHTML = '<button>Inner</button>';
    document.body.append(first, second);
    const closeFirst = modalDialog(() => {})(first);

    // Act
    const closeSecond = modalDialog(() => {})(second);

    // Assert
    expect(error).toHaveBeenCalledWith(expect.stringContaining('A modal is already open'));
    expect(document.activeElement).toHaveTextContent('Inner');
    if (typeof closeSecond === 'function') closeSecond();
    if (typeof closeFirst === 'function') closeFirst();
    first.remove();
    second.remove();
  });

  it('opens a dialog again without a report once the earlier one closed', () => {
    // Arrange
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const dialog = document.createElement('div');
    document.body.append(dialog);
    const close = modalDialog(() => {})(dialog);
    if (typeof close === 'function') close();

    // Act
    const again = modalDialog(() => {})(dialog);

    // Assert
    expect(error).not.toHaveBeenCalled();
    if (typeof again === 'function') again();
    dialog.remove();
  });
});
