import { getContext, setContext } from 'svelte';

const KEY = Symbol('storage meter');

/** The shell gives its pages a way to have the storage meter read again. */
export function provideStorageRefresh(refresh: () => void) {
  setContext(KEY, refresh);
}

/** For a page that changed how much space people have. Does nothing outside the shell. */
export function storageRefresh(): () => void {
  return getContext<(() => void) | undefined>(KEY) ?? (() => {});
}
