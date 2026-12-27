---
title: "src/word runs on Bun on the server and in the browser for a vault: a Bun-only call passes every unit test and refuses the file in the page"
applies_when: changing src/word/src (except main.ts, engine.ts, frames.ts), or a vault Word file says it cannot be edited here
source: loop 47, 2026-12-27
---

`word.ts`, `content.ts`, `repair.ts`, `untouched.ts` and `xml.ts` are also in the web app (`$word-file`). `bun test` and vitest both run
on Bun, so `Bun.*` and `Buffer` work there; the browser has neither, and `serve.ts` turns the error into the refusal "cannot be edited here
without losing a part of it". The real reason is in the browser's console: "The file cannot be edited here." Test a change in
Chromium with a document that reaches it: `src/web/tests/ui/vaultOffice.ui.spec.ts`.
