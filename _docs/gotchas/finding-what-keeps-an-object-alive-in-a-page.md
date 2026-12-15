# Finding what keeps an object alive in a browser page

Cost time on 2026-12-15 (AZ-3940): three wrong answers before the right one.

- Playwright's `setInputFiles` and a locator keep the input element, so its picked files stay alive. Drop files that the
  page itself makes instead (`new DataTransfer()` and a `drop` event).
- Chromium keeps the first object of a type it ever hands to a page (a table of wrapper objects), for example the first
  picked `File`.
- In a heap snapshot the same object has two nodes, one of type `object` and one of type `native`. Search for both, and
  ignore paths through `DevTools console` and `WrapperTypeInfo` before you blame the product.
- A handler made inside a function keeps every variable its sibling closures use, so `worker.onmessage` set in
  `send(message)` kept the first message and its `File`.
