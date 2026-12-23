# The `browsers` container of tests/compose.test.yml: Playwright's own image, whose version must equal `@playwright/test`
# in src/web/package.json, plus the Bun that runs it. The specs are mounted, not copied.
FROM oven/bun:1.4.5-slim@sha256:b780593f3e10918cbdaec3d5a08d52224b9198069a65eb47812085c2ec007643 AS bun
FROM mcr.microsoft.com/playwright:v1.65.0-noble@sha256:9beb546099e11f52d62e505537914870e01a67e0e6b00ae41da4775324e73dbe
COPY --from=bun /usr/local/bin/bun /usr/local/bin/bun
