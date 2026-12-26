---
title: Two sessions cannot run the web UI specs at the same time (port 4173 and one results folder in /tmp)
applies_when: when `bun run test:ui` says port 4173 is used, or a trace file is missing (ENOENT in /tmp/sunnycloud-web-ui-results)
source: 2026-12-23, AZ-4776 beside AZ-4773
---

- `src/web/playwright.ui.config.ts` always serves on 4173 and 4174. Wait until both are free, then start.
- Give each session a results folder of its own: `UI_OUTPUT=<folder>`.
- `ERR_NETWORK_CHANGED` in Chromium on zxstation comes from Docker networks being made and removed by other jobs. Run the spec again.
