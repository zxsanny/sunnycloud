---
title: A fake `fetch` that waits for an abort must hold the `Request`; in Node a collected request never gets the abort
applies_when: writing or changing a web unit test whose fake server leaves a request unanswered until it is aborted
source: 2026-12-13, CI web job of 3f2cea2 (service.resume "removes the record when the upload is cancelled")
---

Use `rejectWhenAborted(request, reject)` from `src/web/tests/support/abortable.ts`; do not listen on `request.signal` yourself.

Node's `Request.signal` follows the signal the caller passed in only while the `Request` object is reachable. A fake that keeps just `request.signal` plus its own pending promise has no root, so a garbage collection removes both. The later `abort()` then reaches nothing, the call never ends, and the test fails about 15 s later in a `vi.waitFor`. It depends on when the collector runs, so it shows up as a rare failure on a loaded CI runner. A browser is not affected: it keeps a request on the wire alive.

To reproduce such a failure, force collections from a temporary setup file:

```ts
import { setFlagsFromString } from 'node:v8';
import { runInNewContext } from 'node:vm';
setFlagsFromString('--expose-gc');
setInterval(runInNewContext('gc') as () => void, 5).unref?.();
```
