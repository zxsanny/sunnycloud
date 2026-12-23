import type { Attachment } from 'svelte/attachments';

const FOCUSABLE =
  'a[href], button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])';

/**
 * The dialogs on screen, topmost last. DESIGN.md section 5 allows no modal on a modal (confirmation happens
 * inline), so a second entry is a programming error: it is reported, never thrown, and the page keeps working
 * with the newest dialog in charge of the focus.
 */
const stack: HTMLElement[] = [];

function focusables(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(FOCUSABLE)];
}

/** The text editor has controls of its own in a shadow root, where the focus is still on the way to the last one. */
function moreInside(element: Element | null | undefined): boolean {
  const inside = element?.shadowRoot;
  if (!inside?.activeElement) return false;
  const controls = [...inside.querySelectorAll(`${FOCUSABLE}, [contenteditable="true"]`)];
  return controls.indexOf(inside.activeElement) < controls.length - 1;
}

/**
 * Makes an element a modal dialog: focus moves in (to `[data-autofocus]`, else the first control), Tab and
 * Shift+Tab stay inside, Escape calls `onclose`, and focus goes back to the opener when it closes. The keys and
 * the focus are watched on the whole document, so a click on the scrim (focus falls to the body) cannot let Tab
 * reach the page behind or stop Escape from closing. Every modal of the app (dialogs, the image viewer, the
 * navigation drawer) uses this, so the trap exists once.
 */
export function modalDialog(onclose: () => void): Attachment<HTMLElement> {
  return (dialog) => {
    if (stack.length > 0) {
      console.error('A modal is already open: confirm inline instead of opening a second one.');
    }
    stack.push(dialog);
    const opener = document.activeElement;
    const top = () => stack[stack.length - 1] === dialog;
    const first = dialog.querySelector<HTMLElement>('[data-autofocus]') ?? focusables(dialog)[0];
    (first ?? dialog).focus();

    function onkeydown(event: KeyboardEvent) {
      // A control that used the key itself (Escape closes the search of the text editor) has answered it.
      if (!top() || event.defaultPrevented) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        onclose();
        return;
      }
      if (event.key !== 'Tab') return;
      const items = focusables(dialog);
      const head = items[0];
      const tail = items[items.length - 1];
      if (head === undefined || tail === undefined) {
        event.preventDefault();
        return;
      }
      const at = items.indexOf(document.activeElement as HTMLElement);
      if (event.shiftKey && at <= 0) {
        event.preventDefault();
        tail.focus();
      } else if (!event.shiftKey && (at === -1 || (at === items.length - 1 && !moreInside(tail)))) {
        event.preventDefault();
        head.focus();
      }
    }

    /** Focus that lands outside the dialog (a script, an element behind) is pulled back in. */
    function onfocusin(event: FocusEvent) {
      if (!top() || !(event.target instanceof Node) || dialog.contains(event.target)) return;
      (focusables(dialog)[0] ?? dialog).focus();
    }

    document.addEventListener('keydown', onkeydown);
    document.addEventListener('focusin', onfocusin);
    return () => {
      document.removeEventListener('keydown', onkeydown);
      document.removeEventListener('focusin', onfocusin);
      stack.splice(stack.indexOf(dialog), 1);
      if (opener instanceof HTMLElement && opener.isConnected) opener.focus();
    };
  };
}
