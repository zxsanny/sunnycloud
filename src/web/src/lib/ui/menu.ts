/** What every menu of the app shares: the look of an item and the keys that move between items. */
export const MENU_ITEM =
  'flex h-10 w-full items-center gap-3 px-3 text-left text-row hover:bg-hover focus-visible:bg-hover disabled:cursor-not-allowed disabled:bg-sunken disabled:text-ink-3 disabled:hover:bg-sunken';

export const menuItems = (menu: HTMLElement | undefined) => [
  ...(menu?.querySelectorAll<HTMLElement>('[role="menuitem"]:not(:disabled)') ?? []),
];

/** The arrow keys, Home and End move the focus between the items; any other key is left alone. */
export function moveInMenu(menu: HTMLElement | undefined, event: KeyboardEvent) {
  const list = menuItems(menu);
  if (list.length === 0) return;
  const at = list.indexOf(document.activeElement as HTMLElement);
  const moves: Record<string, number> = {
    ArrowDown: at + 1,
    // From outside the items Up goes to the last one, as Down goes to the first.
    ArrowUp: at < 0 ? -1 : at - 1,
    Home: 0,
    End: list.length - 1,
  };
  const to = moves[event.key];
  if (to === undefined) return;
  event.preventDefault();
  list[(to + list.length) % list.length]?.focus();
}
