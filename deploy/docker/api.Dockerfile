# Build from the repository root: docker build -f deploy/docker/api.Dockerfile .
# Release image: --build-arg VERSION=X.Y.Z (MAJOR.MINOR.PATCH, no `v`: the web app sends it as its client version; a non-release value such
# as CI's 0.0.0-ci or `dev` keeps package.json's version; a value that looks like a release but is not strict semver
# (`v1.2.3`, `1.2`, `1.2.3-rc.1`) fails the web build). Test image: --build-arg FEATURES=test-clock --build-arg TEST_CLOCK=true
# An image with the vault (v1.2): --build-arg FEATURES=vault; the server and the web app get it together.
# The image carries the web app bundle (src/web) at /usr/share/sunnycloud/web, the default `web_root` that `serve`
# hands to the API's SPA fallback (AZ-3935): one artefact, always in lockstep with the API version.
FROM rust:1.100.1-trixie@sha256:d8efef4176c256ac3b3a94cb964ce570e37906df5a818b4e8a0993a886b5932f AS chef
# Image builds use every CPU of the build host: the 12-job cap of src/.cargo/config.toml is for developer machines
# (_docs/00_problem/restrictions.md).
ENV CARGO_BUILD_JOBS=default
# RUSTUP_TOOLCHAIN overrides src/rust-toolchain.toml, whose extra components and targets are not in the image
ENV RUSTUP_TOOLCHAIN=1.100.1 \
    SQLX_OFFLINE=true
RUN cargo install cargo-chef --version 0.1.78 --locked
WORKDIR /build/src

# sync-core-wasm for the web app's transfer Worker (and vault-core for a vault page), built as CI builds it (src/web/scripts/build-wasm.sh) with the
# wasm-pack and wasm-bindgen pins of scripts/ci/install-tools.sh (SHA-256 checked) and the target of
# src/rust-toolchain.toml; wasm-pack runs with --mode no-install and fetches nothing itself. The same script writes the
# third-party notices of the WASM's crates (cargo-about, offline, scripts/licences and licences/ at the repository root).
FROM chef AS wasm
COPY scripts/ci/install-tools.sh /build/install-tools.sh
RUN rustup target add wasm32-unknown-unknown \
 && TOOLS_BIN=/usr/local/bin /build/install-tools.sh wasm-pack wasm-bindgen cargo-about
COPY licences/ /build/licences/
COPY scripts/licences/ /build/scripts/licences/
COPY src/ ./
RUN CARGO_TARGET_DIR=/build/wasm-target bash web/scripts/build-wasm.sh

# The web app bundle: the bun pin of the repository (tests/mocks/idp uses the same image), the committed lockfile, the
# production build. Bun runs Vite itself (src/web/bunfig.toml); no Node is needed.
FROM oven/bun:1.5.0-alpine@sha256:7e147893b5d516a55e86dddb9e2613c9ff255533f43d88ae870f5fc86e897645 AS web
WORKDIR /build/web
COPY src/web/package.json src/web/bun.lock src/web/bunfig.toml ./
RUN bun install --frozen-lockfile
# .dockerignore keeps a local build's dist and wasm out of the context: both come from this build only.
COPY src/web/ ./
# The save of a Word file, which the page shares with the Word engine (`$word-file` in vite.config.ts).
COPY src/word/src /build/word/src
COPY --from=wasm /build/src/web/wasm ./wasm
# Vite copies public/ with the modes of the build context (a checkout with a default ACL gives 0660), and `serve`
# runs as 10001 and refuses a bundle it cannot read whole: every file world-readable, nothing writable.
# The bundle sends `X-Sunnycloud-Client: web/<version>` and the API's version gate compares it (AZ-4421): a release
# build (VERSION is MAJOR.MINOR.PATCH) makes it the image's VERSION, a non-release VERSION (`0.0.0-ci`, `0.0.0-dev`, `dev`)
# keeps package.json's, and a WEB_VERSION that differs from a release VERSION, or a VERSION that looks like a release but
# is not strict semver, fails the build (src/web/scripts/version.mjs).
ARG VERSION=0.0.0-dev
ARG WEB_VERSION=
ARG FEATURES=
RUN case ",${FEATURES}," in *,vault,*) export WEB_VAULT_PAGE=1 ;; *) export WEB_VAULT_PAGE=0 ;; esac; \
    IMAGE_VERSION="${VERSION}" WEB_VERSION="${WEB_VERSION}" bun run build && chmod -R a+rX,go-w dist

# The Word engine of the Office process (src/word): one script and its WASM files, run by the Bun of the next stage.
FROM oven/bun:1.5.0-alpine@sha256:7e147893b5d516a55e86dddb9e2613c9ff255533f43d88ae870f5fc86e897645 AS word
WORKDIR /build/word
COPY src/word/package.json src/word/bun.lock src/word/bunfig.toml ./
RUN bun install --frozen-lockfile --production
COPY src/word/build.ts ./
COPY src/word/src ./src
RUN bun run build && chmod -R a+rX,go-w dist

# The same Bun for the C library of the last stage.
FROM oven/bun:1.5.0-distroless@sha256:68cb4fac8a13b70a8f4921ef471fef7978959debf5b7381210665a873b354df2 AS bun

FROM chef AS planner
COPY src/ ./
RUN cargo chef prepare --recipe-path /build/recipe.json

FROM chef AS builder
ARG FEATURES=
ARG TEST_CLOCK=false
# The test-clock label takes TEST_CLOCK; refuse a build where it disagrees with the compiled feature
RUN case ",${FEATURES}," in \
      *,test-clock,*) expected=true ;; \
      *) expected=false ;; \
    esac; \
    if [ "${TEST_CLOCK}" != "${expected}" ]; then \
      echo "TEST_CLOCK=${TEST_CLOCK} does not match FEATURES=${FEATURES}" >&2; exit 1; \
    fi
COPY --from=planner /build/recipe.json /build/recipe.json
RUN cargo chef cook --release --locked --recipe-path /build/recipe.json -p sunnycloud-server -p office-runner --features "${FEATURES:-}"
COPY src/ ./
# The one place VERSION enters the build: after the dependency layers and the source copy, so a version bump
# recompiles only the server crate. The binary reports it (`sunnycloud version`, the build_info metric). Set on this RUN
# only, never as ENV: the runtime settings refuse an unknown SUNNYCLOUD_* variable.
ARG VERSION=0.0.0-dev
RUN SUNNYCLOUD_BUILD_VERSION="${VERSION}" cargo build --release --locked -p sunnycloud-server -p office-runner --features "${FEATURES:-}"

# The data server's image (ADR-019, D26, AZ-4517): the same binary on the main database's pinned PostgreSQL image, whose
# programs run the standby and the dated copies as children of `sunnycloud data-server run`. Built with
# `--target data-server` (deploy/data-server/data-server.sh); the last stage below stays the api image, the default target.
FROM postgres:18-trixie@sha256:6ffe8a1f493d046f17c6ba72238347d9b9c63bf90d1dd385ecee394942eaf8bc AS data-server
ARG VERSION=0.0.0-dev
ARG REVISION=unknown
LABEL org.opencontainers.image.source="https://github.com/zxsanny/sunnycloud" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${REVISION}" \
      org.opencontainers.image.licenses="AGPL-3.0-only"
COPY --from=builder /build/src/target/release/sunnycloud /usr/local/bin/sunnycloud
# PostgreSQL refuses to run as root; `postgres` (999) owns the data server's folders (the installer maps them).
USER postgres
ENTRYPOINT ["sunnycloud"]
CMD ["data-server", "run"]
STOPSIGNAL SIGTERM

FROM gcr.io/distroless/cc-debian13:nonroot@sha256:29ee70762214fe8190cea04ef1c0a84a8365879e047ce8f911ae5a5ab2355fa2
ARG VERSION=0.0.0-dev
ARG REVISION=unknown
ARG TEST_CLOCK=false
LABEL org.opencontainers.image.source="https://github.com/zxsanny/sunnycloud" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.revision="${REVISION}" \
      org.opencontainers.image.licenses="AGPL-3.0-only" \
      org.sunnycloud.test-clock="${TEST_CLOCK}"
COPY --from=builder /build/src/target/release/sunnycloud /usr/local/bin/sunnycloud
# Run by the `office` service in a container of its own, never by the api (ADR-009).
COPY --from=builder /build/src/target/release/office-runner /usr/local/bin/office-runner
# Its Word engine; the paths are in src/office/src/engine.rs.
COPY --from=bun /usr/local/bin/bun /usr/local/bin/bun
COPY --from=word /build/word/dist /usr/local/lib/sunnycloud/word
COPY --from=web /build/web/dist /usr/share/sunnycloud/web
USER 10001:10001
EXPOSE 8080 8081 9090
ENTRYPOINT ["sunnycloud"]
CMD ["serve"]
HEALTHCHECK --start-period=120s CMD ["sunnycloud", "healthcheck"]
STOPSIGNAL SIGTERM
