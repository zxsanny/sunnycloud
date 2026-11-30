import type { Attachment } from 'svelte/attachments';

/**
 * Where a list sits in the browser window: how much of it is scrolled above the top, the window's height and the
 * list's width. The page itself scrolls (no inner scroll box), so the list follows the window's scroll and resize
 * events; scroll events of inner boxes are caught too (capture), in case a layout wraps the page in one.
 */
export class ListViewport {
  scrolled = $state(0);
  viewport = $state(0);
  width = $state(0);

  readonly attach: Attachment<HTMLElement> = (element) => {
    const measure = () => {
      const rect = element.getBoundingClientRect();
      this.scrolled = Math.max(0, -rect.top);
      this.viewport = globalThis.innerHeight;
      this.width = rect.width;
    };
    measure();
    const options = { passive: true, capture: true };
    globalThis.addEventListener('scroll', measure, options);
    globalThis.addEventListener('resize', measure);
    // jsdom has no ResizeObserver; the resize event still covers a window that changes size.
    const observer = typeof ResizeObserver === 'function' ? new ResizeObserver(measure) : null;
    observer?.observe(element);
    return () => {
      globalThis.removeEventListener('scroll', measure, options);
      globalThis.removeEventListener('resize', measure);
      observer?.disconnect();
    };
  };
}
