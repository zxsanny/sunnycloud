# Security Audit Report

**Date**: 2026-11-30
**Scope**: sunnycloud, the whole repository, plus the live MVP host zxstation and the public site `drive.zxsanny.com` (read-only probes)
**Trigger**: owner request after a social media post claiming "a frontier AI lab cracked 2048-bit RSA"
**Verdict**: **FAIL** (1 Critical, 2 High)

**Status update 2026-11-30, 07:52 UTC**: I1 is mitigated on the live host. The owner approved hardening the decoder units in `scripts/dev/mvp-lib.sh` `decoder_isolation`. A probe unit with the same properties could no longer reach any of these:
- the secrets, blobs, `/develop` or `~/.ssh`;
- `/run/user`, D-Bus or the Docker API;
- the api's log, `/proc/<pid>/environ` or PID;
- `unshare` or inet sockets.

ffmpeg, ffprobe and vips decode in the sandbox, and the worker accepted both decoders ("decoder slot ready").

Still open:
- the self-check that matches mount names;
- moving the decoders to the shipped container;
- I2 (no backups), which keeps the verdict at FAIL.

**Status update 2026-11-30, 08:03 UTC**: I3 is mitigated. The api and worker units now get the same base sandbox: their own PID namespace, home and `/run` hidden, `/develop` reduced to what each process needs, no new namespaces, and a system-call filter. The worker sees only its token and the scratch and socket folders. The api sees the secrets folder (without the Postgres superuser password and `mvp.env`) and the blobs.

Verified live:
- A sign-in started through `https://drive.zxsanny.com` returns 201 with a Google authorization URL, which proves DNS, outbound HTTPS and the DB write work.
- Both decoder slots are ready.
- A throwaway unit with the api's properties cannot reach `~/.ssh`, `/run/user`, the Docker, D-Bus, snapd or sshd sockets, other projects, the Postgres superuser password or other processes.

The decoders now run under tini (`docker-init`), as `init: true` does in the container, so SIGTERM stops them in 0.04 s instead of waiting 60 s.

Residual: the api and worker still share the host's loopback, so they can reach other local TCP services.

N1 is withdrawn: the listener on `192.168.88.100:8080` belongs to another program, not sunnycloud. The api listens only on 127.0.0.1.

Details are in `dependency_scan.md`, `static_analysis.md`, `owasp_review.md` and `infrastructure_review.md` in this folder.

## Summary

| Severity | Count |
|----------|-------|
| Critical | 1 (mitigated) |
| High     | 2 (I3 mitigated, I2 open) |
| Medium   | 11 |
| Low      | 21 |

## RSA exposure (the question that started this audit)

**The claim.** No report confirms that 2048-bit RSA was broken. The nearest real events in 2026:
- Google DeepMind reported two weaknesses in legacy 1024-bit RSA (2026-11-06) and stated that 2048-bit keys remain secure.
- AI-assisted teams factored RSA-260 (862 bits) and RSA-896.

The cost of breaking RSA grows very fast with key size, so 2048 bits is still far out of reach. Treat the post as a prompt to check, not as news.

**Where RSA appears in sunnycloud:**

| Place | What RSA does there | If RSA-2048 fell |
|---|---|---|
| `rsa 0.9.10` via `openidconnect` (`src/Cargo.lock`, `cargo tree -i rsa`) | Verifies RS256 ID tokens signed by Google, Apple and other OIDC providers | Someone could forge an ID token and sign in as any user. The fix sits with the providers (they choose RS256). Locally: pin the accepted algorithms (S5). |
| Cloudflare edge certificate | Not RSA: ECDSA P-256 (live probe) | Not affected |
| Origin Caddy certificate | Not RSA: ECDSA P-256 default, TLS 1.3 only | Not affected |
| SOPS secrets | Not RSA: age X25519 | Not affected by RSA. Still exposed to a future quantum attack on public ciphertext (I7). |
| Desktop update signing | Not RSA: Ed25519 | Not affected |
| SSH | Agent keys are Ed25519. zxstation's sshd still offers an RSA host key | Low risk (I14) |
| Tests and third-party keys | Mock IdP RSA-2048, a scan fixture, the PGDG apt key, the FFmpeg key | Not secrets of this project |

**The post's checklist, applied here:**

1. **SSH keys to Ed25519**: client keys already are. Remove the RSA host key from sshd (I14).
2. **TLS 1.3 with ECDSA**: the origin already does this. The Cloudflare edge is ECDSA but also accepts TLS 1.2. Set Cloudflare's minimum to TLS 1.3 if every client supports it.
3. **RSA-encrypted email**: not relevant to this project.

The real long-term crypto risk is not RSA. It is the public, classically encrypted SOPS secrets in git (I7: harvest now, decrypt later) and TLS key exchange without a post-quantum hybrid. Go-based Caddy and Cloudflare already offer X25519MLKEM768; check that it is negotiated.

## OWASP Top 10 2025 Assessment

| Category | Status | Findings |
|----------|--------|----------|
| A01 Broken Access Control | FAIL | 3 (I1 Critical) |
| A02 Security Misconfiguration | FAIL | 10 |
| A03 Software Supply Chain Failures | FAIL | 4 |
| A04 Cryptographic Failures | FAIL | 6 |
| A05 Injection | PASS | — |
| A06 Insecure Design | FAIL | 4 |
| A07 Authentication Failures | FAIL | 5 |
| A08 Software or Data Integrity Failures | PASS_WITH_WARNINGS | 4 |
| A09 Security Logging and Alerting Failures | FAIL | 3 |
| A10 Mishandling of Exceptional Conditions | PASS | — |

A finding can count in more than one category.

## Findings

| # | Severity | Category | Location | Title |
|---|----------|----------|----------|-------|
| I1 | **Critical** | A01 / A02 | `scripts/dev/mvp-lib.sh:89-95`, `src/decoder/src/self_check.rs:16` | Live decoder sandbox can read the secrets and `~/.ssh`, and reaches the Docker API, so a hostile upload can lead to root |
| I2 | High | A06 (ops) | `_docs/OPERATOR_TODO.md:10` (N2) | No backups of the DB, the blobs or the master key |
| I3 | High | A02 | `scripts/dev/mvp-lib.sh:130-138` | The internet-facing api and the worker run as the login user (in the `docker` group) with no sandbox |
| S1 | Medium | A07 / A06 | `src/shared/ratelimit/src/table.rs:57`, `bucket.rs:164` | Per-IP limits use the exact IPv6 address and can be flushed |
| S2 | Medium | A04 | `src/shared/db/Cargo.toml:14` | Plaintext API-to-Postgres and worker-to-API connections |
| S3 | Medium | A07 | `src/components/08_media_jobs/src/config.rs:80` | Worker secret has no strength floor and no lockout |
| S4 | Medium | A09 | `src/migrations/20261105100000_create_audit_log_table.up.sql:34` | Runtime role can purge the whole audit log |
| I4 | Medium | A04 | `_docs/04_deploy/mvp_exposure_review.md:24` | Cloudflare sees plaintext; the origin hop is not authenticated; the origin is open to the internet |
| I5 | Medium | A07 | `deploy/compose/Caddyfile.mvp:32,43` | Behind Cloudflare every visitor on an edge shares one rate-limit bucket |
| I6 | Medium | A03 | `.github/dependabot.yml:7` | Caddy and Postgres compose image pins get no updates |
| I7 | Medium | A04 | `.sops.yaml:6-7` | Public ciphertext under shared, plaintext-stored X25519 keys |
| I8 | Medium | A02 | `deploy/compose/Caddyfile.mvp` | Live web pages lack HSTS, nosniff and Referrer-Policy; CSP lacks `object-src` |
| C1 | Medium | A04 (design) | `19_vault_core/description.md:33` | Passphrase change does not rotate the vault key |
| C2 | Medium | A03 | `src/vault-core/Cargo.toml:29` | Unaudited `aead-stream` for vault content |
| I9–I14 | Low | various | see `infrastructure_review.md` | Header extras, container hardening, edge log, `.gitignore`, image signing, sshd RSA host key |
| S5–S10 | Low | various | see `static_analysis.md` | ID-token algorithm allowlist, uncached discovery, dev flag in production, share-password floor, setup token on stdout, SSRF allowlist |
| C3–C9 | Low | various | see `static_analysis.md` | Unverified large downloads, `http:` authorize URL, umask, Android backup, debug-key release, invite token in history, updater expiry |
| D1 | Low | A03 | `src/Cargo.lock:72` | `curve25519-dalek 5.0.0` RUSTSEC-2026-0620 (AVX-512 backend not used here); CI advisories job is red |
| D2 | Low | A03 | `src/deny.toml:9` | Stale ignore for `basic-toml` |

### Finding Details

**I1: Decoder escape to host root** (Critical / A01, A02)
- **Location**: `scripts/dev/mvp-lib.sh:89-95`; `src/decoder/src/self_check.rs:16`.
- **Description**:
  - The decoders parse uploaded media with ffmpeg and libvips. They run as the login user, and their only isolation is `PrivateNetwork`, `ReadOnlyPaths=/`, `NoNewPrivileges` and no capabilities.
  - A process with exactly these properties could read `secrets-dev/` and `~/.ssh`, and got `OK` from the Docker API socket (tested live 2026-11-30, nothing secret read).
  - The self-check passes because it looks only for container mount names.
- **Impact**: one exploitable bug in ffmpeg or libvips, triggered by an upload, gives:
  - the master key and every blob;
  - the age key, which decrypts every SOPS file in git history;
  - the SSH keys;
  - root on zxstation through Docker.
- **Remediation**:
  - **Now**: in the decoder units add `InaccessiblePaths=/run/docker.sock /var/run/docker.sock <secrets> <blobs> %h/.ssh %h/.config`, `ProtectHome=tmpfs`, `PrivateUsers=yes`, `RestrictAddressFamilies=AF_UNIX` and a `SystemCallFilter`.
  - **Then**: run the decoders as the shipped container, and change the self-check to test that the real paths and the socket cannot be accessed.

**I2: No backups** (High)
- **Description**: the DB, the blobs and the master key are on one disk.
- **Remediation**:
  - An offline copy of the master key (N2).
  - A scheduled `pg_dump` plus a restic or borg backup to another disk or host.
  - A restore drill.

**I3: api and worker unsandboxed** (High)
- **Description**: an RCE in the public api runs as a user who is in the `docker` group, which means host root.
- **Remediation**: the same systemd hardening as I1 (keep inet sockets for the api), or the distroless containers.

The Medium and Low details, with exact fixes, are in the phase reports.

## Dependency Vulnerabilities

| Package | Advisory | Severity | Fix Version |
|---------|-----|----------|-------------|
| curve25519-dalek 5.0.0 | RUSTSEC-2026-0620 | Low here (AVX-512 backend not enabled) | >= 5.1.0 |
| rsa 0.9.10 | RUSTSEC-2023-0071 (accepted until 2027-02-04) | Not reachable (verification only) | none upstream |

Web (`bun audit`, 302 packages) and Flutter (`pub get`): no advisories.

## Recommendations

### Immediate (Critical/High)
1. Harden the decoder units (I1). Also consider removing the login user from the `docker` group, or moving the MVP to rootless Docker.
2. Sandbox the api and worker units (I3).
3. Back up the master key offline, plus the DB and blobs (I2).

### Short-term (Medium)
- Lock the origin to Cloudflare, or drop the proxy; set "Full (strict)"; take the client IP from `CF-Connecting-IP` (I4, I5).
- Group IPv6 by /64 in the rate limiter and stop evicting tripped buckets (S1).
- ~~Clamp `audit_log_purge` (S4).~~ Fixed 2026-11-30: migration `20261130100000_clamp_audit_log_purge` keeps every row younger than 90 days by the database clock, whatever cutoff the caller passes. Not yet on the live host: it needs a rebuild and `sunnycloud migrate`.
- Add a worker-secret floor, and bind internal listeners to loopback by default (S3).
- Add web-page headers to `Caddyfile.mvp` and run its check in CI (I8).
- Add Dependabot coverage for compose images (I6).
- Use project-only, hardware- or passphrase-protected age keys (I7).
- Plan vault key rotation and the `aead-stream` review (C1, C2).
- Use TLS or a unix socket for the internal hops, or record a waiver (S2).

### Long-term (Low / Hardening)
- `cargo update -p curve25519-dalek` and drop the stale ignore (D1, D2).
- Pin the accepted ID-token algorithms (S5).
- Remove the sshd RSA host key (I14).
- Set the Cloudflare TLS minimum to 1.3.
- Confirm the post-quantum hybrid key exchange (X25519MLKEM768) is negotiated.
- The remaining Lows listed above.

### Needs DAST / live verification
Exact commands are in `infrastructure_review.md` and `static_analysis.md`. They cover:
- testssl against the edge and the origin, and the Cloudflare zone settings;
- the limiter flush with rotating IPv6 addresses;
- calling `audit_log_purge` as the runtime role;
- the Windows named-pipe DACL;
- the Android backup contents.
