# The `browsers` container of tests/compose.test.yml: Playwright's own image, whose version must equal `@playwright/test`
# in src/web/package.json, plus the Bun that runs it. The specs are mounted, not copied.
FROM oven/bun:1.5.0-slim@sha256:87bb0c95059d336a4f0eeb75385e4035a6027e7323ac0d91587c2fa83e44123d AS bun
FROM mcr.microsoft.com/playwright:v1.65.0-noble@sha256:9beb546099e11f52d62e505537914870e01a67e0e6b00ae41da4775324e73dbe
COPY --from=bun /usr/local/bin/bun /usr/local/bin/bun
