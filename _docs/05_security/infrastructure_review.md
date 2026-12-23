# Infrastructure, CI and Configuration Review

**Date**: 2026-11-30
**Scope**: `deploy/`, `.github/`, `scripts/`, `tests/compose*.yml`, `.sops.yaml`, ignore files, the live MVP host (zxstation) and the public edge `drive.zxsanny.com`.
**Method**: read-only review of the repo, plus live read-only probes: `openssl s_client`, `curl -I`, `systemctl --user show`, and one `systemd-run` access test that uses the decoder's own sandbox properties and reads no secret value.

## What is solid

- CI actions are pinned by SHA, `permissions: contents: read`, there is no `pull_request_target`, `persist-credentials: false`, and CI uses no secrets.
- cargo-deny, cargo-audit, bun audit and gitleaks (over the full history) run in CI.
- Every image is pinned by digest. The api and worker images are distroless `nonroot`, with a numeric `USER` and a healthcheck.
- The decoder container in the dev and test compose files has `network_mode: none`, `read_only`, uid 10003, `cap_drop ALL`, `no-new-privileges` and the seccomp profile `deploy/seccomp/decoder.json`.
- Postgres is bound to 127.0.0.1. Caddy allows TLS 1.3 only, uses ECDSA P-256 certificates (the default) and has its admin API off.
- All `deploy/vault/mvp/*.sops` files are SOPS-encrypted (AES-256-GCM with a MAC).
- The desktop update manifest is signed offline with Ed25519. `src/desktop/daemon/src/updater/sign.rs:18` refuses to sign under `CI`/`GITHUB_ACTIONS`.

## Findings

### I1. Critical: the live MVP decoder sandbox gives a path to root on zxstation

**Status: mitigated 2026-11-30.** `decoder_isolation` now applies the following to the decoder units, and the decoder units were restarted:
- `/develop` and `/run` are replaced by empty read-only folders, with only the binary, the socket folder and the scratch folder bound in.
- `ProtectHome`, `PrivateTmp`, `PrivateUsers` and `PrivatePIDs` are set, with `ProtectProc=invisible`.
- Sockets are `AF_UNIX` only, with `RestrictNamespaces`, `SystemCallFilter=@system-service ~@debug` (EPERM) and the kernel-protection set.

**Verified**:
- A probe with these properties cannot reach any target listed below.
- A real ffmpeg, ffprobe and vips decode works.
- The worker reports "decoder slot ready" for both lanes.

**Still open**:
- the self-check change;
- the container form.
- **Location**: `scripts/dev/mvp-lib.sh:89-95` (the only isolation is `NoNewPrivileges`, an empty `CapabilityBoundingSet`, `PrivateNetwork`, `ReadOnlyPaths=/` and two `ReadWritePaths`), `scripts/dev/mvp-lib.sh:32` (the decoders run as the login user), and `src/decoder/src/self_check.rs:16` (the check looks only for the container mount names).
- **Requirement broken**: `_docs/00_problem/security_approach.md:6`: decoders have "no network, no credentials and no blob mount".
- **Live evidence (2026-11-30)**: a `systemd-run --user` process with exactly these properties printed `SECRETS_DIR_READABLE`, `DATA_DIR_LISTABLE`, `SSH_DIR_READABLE` and got `OK` from `GET /_ping` on `/var/run/docker.sock`. `id -nG` shows the login user is in the `docker` group. `systemctl --user show sunnycloud-mvp-decoder-general.service` reports `ProtectHome=no`, `PrivateUsers=no`, an empty `InaccessiblePaths`, and no `SystemCallFilter` or `RestrictAddressFamilies`.
- **Why**: a read-only mount still allows reading files and `connect()` on unix sockets. On the host the forbidden paths are not mount points, so the self-check passes and the worker treats the runner as isolated.
- **Impact**: the decoders parse hostile uploads with ffmpeg and libvips. A code-execution bug in either one gives:
  - the master key, the DB URLs and the worker token from `secrets-dev/`;
  - every blob;
  - `~/.ssh` and the age key `~/.config/sops/age/keys.txt`, which decrypts every SOPS file in the repo history;
  - root on the host through the Docker API.
- **Remediation**:
  - **Today**: add `InaccessiblePaths=/run/docker.sock /var/run/docker.sock <secrets dir> <data>/blobs %h/.ssh %h/.config`, `ProtectHome=tmpfs`, `PrivateUsers=yes`, `RestrictAddressFamilies=AF_UNIX`, `SystemCallFilter=@system-service` and `SystemCallFilter=~@debug ptrace process_vm_readv process_vm_writev` to the decoder units. Also consider taking the login user out of the `docker` group (use rootless Docker or `sudo docker`).
  - **Right fix**: run the decoders as the shipped decoder container, as compose.dev does.
  - **Self-check**: make it test that the real secret and blob paths and the Docker socket cannot be accessed (`access()`/`connect()`), instead of matching mount names.

### I2. High: no backups of the database, the blobs or the master key
- **Location**: `_docs/04_deploy/mvp_exposure_review.md:67,78`, `_docs/OPERATOR_TODO.md:10` (item N2 is still open).
- **Impact**: one disk failure loses every stored file. The only independent copy of the master key is the age-encrypted file in git.
- **Remediation**:
  - Close N2: an offline copy of the master key.
  - Schedule a `pg_dump` plus a restic or borg backup of the blobs to another disk or host, under a repository key that is kept offline.
  - Run a restore drill.

### I3. High: the api and worker host units have no sandbox

**Status: mitigated 2026-11-30.** `service_isolation` in `scripts/dev/mvp-lib.sh` applies the shared `hardening_base` plus TCP and DNS, and binds back only the files each process needs. Verified: a public sign-in begin returns 201; the probe list is in `security_report.md`. Residual: the loopback is shared with other local services.
- **Location**: `scripts/dev/mvp-lib.sh:130-138`. `isolation` stays empty for everything that is not `decoder-*`.
- **Impact**: an RCE in the internet-facing api runs as the login user. That user has the SSH and age keys and is in the `docker` group, so the RCE becomes root.
- **Remediation**: give these units the same systemd hardening as I1, keeping `AF_INET`/`AF_INET6` for the api. Better: run them as their distroless images, as `compose.dev.yml` already does.

### I4. Medium: Cloudflare sits in front of the origin, and the origin is open
- **Location**: `_docs/04_deploy/mvp_exposure_review.md:24,45,74`, `deploy/compose/Caddyfile.mvp:13`.
- **Live evidence**: responses carry `server: cloudflare`. The edge certificate is Let's Encrypt `YE2`, ECDSA P-256. The edge accepts TLS 1.3 (`TLS_AES_256_GCM_SHA384`) and also TLS 1.2 (`ECDHE-ECDSA-CHACHA20-POLY1305`), and rejects TLS 1.1.
- **Impact**:
  - Cloudflare sees all non-vault file bodies in clear.
  - The origin still runs a staging certificate, so Cloudflare cannot use "Full (strict)", and the Cloudflare-to-origin hop is not authenticated.
  - Ports 80 and 443 are forwarded to the whole internet, so anyone can bypass Cloudflare.
- **Remediation**: either turn the Cloudflare proxy off (grey cloud) so Caddy terminates TLS 1.3 itself, or:
  1. move to the production ACME CA, or a Cloudflare Origin CA ECDSA certificate;
  2. set SSL to "Full (strict)", plus Authenticated Origin Pulls;
  3. firewall 443 to Cloudflare's address ranges.

### I5. Medium: per-IP rate limits collapse behind Cloudflare
- **Location**: `deploy/compose/Caddyfile.mvp:32,43` (`header_up X-Forwarded-For {remote_host}`).
- **Impact**: `{remote_host}` is a Cloudflare edge address, so all visitors behind one edge share one per-IP bucket. The sign-in limit (10 per minute per IP) becomes a lockout tool, and the abuse log records Cloudflare addresses instead of attackers.
- **Remediation**: in Caddy, set `trusted_proxies static <Cloudflare ranges>` and `client_ip_headers CF-Connecting-IP`, and send `header_up X-Forwarded-For {client_ip}`. Do this only after the origin is locked to Cloudflare (I4).

### I6. Medium: compose and edge images get no update PRs
- **Location**: `.github/dependabot.yml:7-11` covers only `/deploy/docker` and `/deploy/tests`.
- **Impact**: the digest pins of the internet-facing Caddy (`deploy/compose/compose.mvp.yml`) and of Postgres do not move. Caddy has been pinned since 2026-11-20 and Postgres since 2026-11-05.
- **Remediation**: add `docker-compose` ecosystem entries for `/deploy/compose` and `/tests`, or a scheduled digest-freshness job.

### I7. Medium: the MVP secrets are public ciphertext under shared classical keys
- **Location**: `.sops.yaml:2,6-7`, `_docs/04_deploy/mvp_runbook.md:97-109`.
- **Impact**:
  - Two age X25519 identities protect every MVP secret, and the same two keys also serve another project.
  - The laptop identity is a plaintext `keys.txt`.
  - A future leak of either key decrypts every past version in git history; rotating the keys cannot remove that history.
  - The ciphertext is public and classical, so it is open to harvest-now-decrypt-later.
- **Remediation**:
  - Use identities for this project only.
  - Protect them with a passphrase or hardware (`age-plugin-yubikey` or `age-plugin-tpm`).
  - Plan for hybrid post-quantum age recipients once SOPS supports them. `scripts/dev/secrets-check.sh:13` will need to accept them.
  - `security_approach.md:12` ("never from git") contradicts decision D15: update the document. **Done 2026-12-23.**

### I8. Medium: the live web pages miss the API's security headers
- **Location**: `deploy/compose/Caddyfile.mvp` (the web handle). Compare `deploy/compose/Caddyfile:128-130`.
- **Live evidence**: `GET /` returns only a CSP. `/api/...` returns HSTS, nosniff and `Referrer-Policy: no-referrer`.
- **Impact**:
  - Before the first API call, a visit can be downgraded to HTTP.
  - The CSP has no explicit `object-src 'none'`. `default-src 'self'` limits it, but the release file has it and this file has drifted.
  - `deploy/tests/check-caddyfile.sh` checks only the release file and is not run in CI.
- **Remediation**:
  - On the web handle in `Caddyfile.mvp`, add HSTS, `X-Content-Type-Options nosniff` and `Referrer-Policy no-referrer`, and add `object-src 'none'` to the CSP.
  - Copy the raw-URI matchers from the release file.
  - Run `check-caddyfile.sh` with `CADDYFILE=…mvp` in CI.

### I9. Low: header hardening
- **Location**: `src/components/11_http_api/src/middleware/headers.rs:7`.
- **What is missing**: HSTS has no `includeSubDomains`. There is no `Cross-Origin-Opener-Policy: same-origin` and no `Permissions-Policy`.
- **Remediation**: add both headers. Add `includeSubDomains` once every subdomain is HTTPS-only.

### I10. Low: container hardening gaps
- **Location**: `deploy/compose/compose.mvp.yml:23-70`.
- **What is missing**: MVP Caddy runs as root in the container, without `read_only` and without a healthcheck. The db service has no `cap_drop` and no `no-new-privileges`.
- **Remediation**:
  - Caddy: set a non-root `user:`, `read_only: true` with a tmpfs, and a healthcheck.
  - db: `security_opt: [no-new-privileges:true]`, plus `cap_drop: [ALL]` with the minimum `cap_add`.

### I11. Low: no access log at the edge
- **Location**: `deploy/compose/Caddyfile.mvp` has no `log` directive.
- **Remediation**: add a JSON access log with size-based rotation, and leave out the token paths (`/s/<token>`).

### I12. Low: `.gitignore` covers only `.env`
- **Location**: `.gitignore:5`.
- **What is missing**: `.env.local`, `.env.ci`, `*.pem`, `*.key` and `keys.txt` are not ignored. Gitleaks in CI reduces the risk.
- **Remediation**: add `.env.*`, `!*.example`, `*.pem`, `*.key` and `**/keys.txt`.

### I13. Low: images are not signed and have no provenance
- **Location**: `scripts/ci/build-images.sh:3`.
- **Remediation**: when the release job is written, sign the images with cosign keyless and publish SBOM and provenance attestations.

### I14. Low: zxstation's sshd still offers an RSA host key
- **Location**: `/etc/ssh/ssh_host_rsa_key.pub` exists, and `sshd_config` keeps the default `HostKey` set.
- **What is fine**: `PasswordAuthentication no`. The SSH agent holds only Ed25519 keys.
- **Remediation**: in `sshd_config.d/`, set `HostKey /etc/ssh/ssh_host_ed25519_key`, and set `PubkeyAcceptedAlgorithms` to Ed25519 and ECDSA only. Check the result with `sudo sshd -T`.

## Infra crypto inventory

| Item | Algorithm | Note |
|---|---|---|
| Visitor TLS (Cloudflare edge) | TLS 1.3 / 1.2, ECDSA P-256 certificate (Let's Encrypt YE2) | Settings live outside the repo. Check whether Cloudflare falls back to RSA: `openssl s_client -connect drive.zxsanny.com:443 -servername drive.zxsanny.com -tls1_2 -sigalgs RSA-PSS+SHA256:RSA+SHA256` |
| Origin TLS (Caddy) | TLS 1.3 only, ECDSA P-256 (default) | Staging CA today |
| Secrets at rest | SOPS AES-256-GCM, age X25519 recipients | No PGP, no KMS |
| Update signing | Ed25519, offline, 2 pinned keys | |
| Postgres auth | SCRAM-SHA-256 | |
| SSH (zxstation) | Ed25519 agent keys; sshd host keys RSA + ECDSA + Ed25519 | I14 |
| RSA, production paths | `rsa` crate: verifies identity-provider RS256 ID tokens only | Upstream choice of Google and other providers |
| RSA, test / third party | Mock IdP RSA-2048 (`tests/mocks/idp/src/jwt.ts:16`), a scan fixture, the PGDG apt key (RSA-4096, pinned by fingerprint), the FFmpeg release key (RSA; the build pins SHA-256 and does not verify the signature) | Not secrets of this project |
