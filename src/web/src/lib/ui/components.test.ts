import { render, screen } from '@testing-library/svelte';
import CircleCheck from '@lucide/svelte/icons/circle-check';
import { createRawSnippet } from 'svelte';
import { describe, expect, it } from 'vitest';
import Button from './Button.svelte';
import Chip from './Chip.svelte';
import Field from './Field.svelte';
import ProgressBar from './ProgressBar.svelte';
import Skeleton from './Skeleton.svelte';

const text = (value: string) => createRawSnippet(() => ({ render: () => `<span>${value}</span>` }));

describe('a disabled button (AC-6)', () => {
  it('says why it is disabled and uses the disabled tokens, not opacity', () => {
    // Act
    render(Button, {
      variant: 'primary',
      disabled: true,
      disabledReason: 'Folder sharing is not available in this version',
      children: text('Share link'),
    });

    // Assert
    const button = screen.getByRole('button', { name: 'Share link' });
    expect(button).toBeDisabled();
    expect(button).toHaveAccessibleDescription('Folder sharing is not available in this version');
    expect(button).toHaveClass(
      'disabled:bg-sunken',
      'disabled:text-ink-3',
      'disabled:cursor-not-allowed',
    );
    expect(button.className).not.toMatch(/opacity/);
  });

  it('shows a spinner inside the button while it waits, and the spinner stops under reduced motion', () => {
    // Act
    render(Button, { loading: true, children: text('Save') });

    // Assert
    const button = screen.getByRole('button', { name: 'Save' });
    expect(button).toBeDisabled();
    expect(button).toHaveAttribute('aria-busy', 'true');
    expect(button.querySelector('svg')).toHaveClass('animate-spin', 'motion-reduce:animate-none');
  });
});

describe('a field in error (AC-6)', () => {
  it('shows its message under the input with an alert icon and marks the input invalid', () => {
    // Act
    render(Field, { label: 'Setup token', mono: true, error: 'This token is not valid.' });

    // Assert
    const input = screen.getByLabelText('Setup token');
    expect(input).toHaveAttribute('aria-invalid', 'true');
    expect(input).toHaveAccessibleDescription('This token is not valid.');
    expect(input).toHaveClass('border-danger', 'font-code');
    const message = screen.getByText('This token is not valid.');
    expect(message.querySelector('svg')).not.toBeNull();
    expect(message).toHaveClass('text-danger');
  });
});

describe('a skeleton (AC-6)', () => {
  it('pulses on the sunken token and stops the pulse under reduced motion', () => {
    // Act
    const { container } = render(Skeleton, { class: 'h-3 w-20' });

    // Assert
    const block = container.querySelector('span');
    expect(block).toHaveClass('animate-pulse-soft', 'motion-reduce:animate-none', 'bg-sunken');
    expect(block).toHaveAttribute('aria-hidden', 'true');
  });
});

describe('the progress bar', () => {
  it('reports its value and sizes its fill with an SVG attribute, never a style attribute', () => {
    // Act
    const { container } = render(ProgressBar, { value: 43.4, label: 'movie.mov uploaded' });

    // Assert
    const bar = screen.getByRole('progressbar', { name: 'movie.mov uploaded' });
    expect(bar).toHaveAttribute('aria-valuenow', '43');
    expect(container.querySelector('rect')).toHaveAttribute('width', '43%');
    expect(container.querySelector('rect')).toHaveClass('fill-action');
    expect(container.querySelector('[style]')).toBeNull();
  });

  it('switches a paused bar to the warning colour', () => {
    // Act
    const { container } = render(ProgressBar, { value: 71, label: 'archive.zip', paused: true });

    // Assert
    expect(container.querySelector('rect')).toHaveClass('fill-warning');
  });

  it.each([
    [-5, '0'],
    [180, '100'],
  ])('clamps %s to %s', (value, shown) => {
    // Act
    render(ProgressBar, { value, label: 'x' });

    // Assert
    expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', shown);
  });
});

describe('a chip', () => {
  it('shows a status with its icon and the matching tokens', () => {
    // Act
    const { container } = render(Chip, {
      variant: 'success',
      icon: CircleCheck,
      children: text('Verified'),
    });

    // Assert
    const chip = container.querySelector('span');
    expect(chip).toHaveTextContent('Verified');
    expect(chip).toHaveClass('bg-success-bg', 'text-success', 'h-6', 'rounded-full');
    expect(chip?.querySelector('svg')).not.toBeNull();
  });

  it('shows a highlight chip in the sun fill with its dark text', () => {
    // Act
    const { container } = render(Chip, { variant: 'highlight', children: text('New') });

    // Assert
    expect(container.querySelector('span')).toHaveClass('bg-sun-fill', 'text-sun-on');
  });
});
