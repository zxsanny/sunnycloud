# A Worker loses what is sent before it listens

**Symptom.** The page waits for ever for a module Worker's first answer ("Opening the file"), about every third time, more often
on a busy machine. No error anywhere.

**Cause.** A module Worker that awaits something at its top level (a dynamic `import()`, loading WebAssembly) before it sets
`onmessage` is taken for started by the browser: messages that came meanwhile are handed out with nobody to hear them.

**Fix.** Import statically, set `onmessage` in the first run of the module, and let the handler await the loading
(`src/web/src/lib/live/sheet/sheet.worker.ts`). Unit tests do not show it; opening the file fifty times in a real browser does.
Found in loop 28, 2026-12-23.
