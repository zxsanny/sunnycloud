// The AC-3 probe: 64 MiB of JavaScript heap (8 Mi doubles in one array, so it is GC heap, not an external buffer),
// held until released.
let held = null;
globalThis.heapProbe = {
  allocate() {
    held = new Array(8 * 1024 * 1024).fill(1.5);
    return held.length * 8;
  },
  release() {
    held = null;
  },
};
