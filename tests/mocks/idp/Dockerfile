# The mock identity provider as a container of the black-box test stack (tests/compose.test.yml). Build from this directory.
# It approves any sign-in: it is attached to the isolated test networks only and never published.
FROM oven/bun:1.5.0-alpine@sha256:7e147893b5d516a55e86dddb9e2613c9ff255533f43d88ae870f5fc86e897645
WORKDIR /app
COPY package.json bun.lock ./
RUN bun install --frozen-lockfile --production
COPY --chown=bun:bun src ./src
USER bun
EXPOSE 9000
CMD ["bun", "src/main.ts"]
