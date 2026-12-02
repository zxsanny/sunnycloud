#!/usr/bin/env bash
# AZ-4447: the release compose file (deploy/compose.yml) parses with the required variables set and has the documented
# properties (containerization.md, "Docker Compose - Operator install"): the fixed `proxy` and `backend` subnets, Caddy
# at 172.29.1.2 on `proxy` with the network alias ${PUBLIC_HOST} (AZ-4420: the api reaches its public URL through Caddy,
# no hairpin NAT), no `extra_hosts` on the api, every image pinned (a digest, or for the decoder the moving :<semver>
# tag), the file refused without PUBLIC_HOST.
# Needs: docker compose (config only: nothing is pulled or started), python3. The values below are dummies, never secrets.
# COMPOSE_FILE overrides the file (a seeded copy proves the checks can fail).
set -euo pipefail
# shellcheck source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

COMPOSE_FILE="${COMPOSE_FILE:-$REPO_ROOT/deploy/compose.yml}"
HOST="cloud.example.org"
DIGEST="sha256:$(printf 'a%.0s' {1..64})"
# The required variables of the file, as dummies.
DUMMY=("PUBLIC_HOST=$HOST" "SUNNYCLOUD_VERSION=1.0.0" "API_IMAGE_DIGEST=$DIGEST" "WORKER_IMAGE_DIGEST=$DIGEST"
  "BLOB_PATH=/srv/sunnycloud/blobs" "SCRATCH_PATH=/srv/sunnycloud/scratch")

compose_config() { # compose_config <env args...>: the resolved file as JSON, in a clean environment
  env -i PATH="$PATH" HOME="${HOME:-/nonexistent}" "$@" timeout 60 docker compose -f "$COMPOSE_FILE" config --format json </dev/null
}

if [[ ! -f "$COMPOSE_FILE" ]]; then fail "$COMPOSE_FILE does not exist"; finish; fi

if ! cfg="$(compose_config "${DUMMY[@]}" 2>&1)"; then
  fail "docker compose config does not parse: $cfg"
  finish
fi
pass "docker compose config parses"

python3 -I -c '
import json, re, sys

host, digest = sys.argv[1], sys.argv[2]
cfg = json.loads(sys.stdin.read())
bad = []

def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what)
    if not ok:
        bad.append(what)

services = cfg.get("services", {})
check(set(services) == {"caddy", "migrate", "api", "db", "worker", "decoder-interactive", "decoder-general"},
      "services: caddy, migrate, api, db, worker, decoder-interactive, decoder-general (" + ", ".join(sorted(services)) + ")")

# The two networks, with the fixed subnets (so SUNNYCLOUD_TRUSTED_PROXIES can name Caddy).
def subnets(name):
    return [c.get("subnet") for c in cfg.get("networks", {}).get(name, {}).get("ipam", {}).get("config", [])]
check(subnets("proxy") == ["172.29.1.0/24"], "network proxy has the fixed subnet 172.29.1.0/24")
check(subnets("backend") == ["172.29.0.0/24"], "network backend has the fixed subnet 172.29.0.0/24")
check(set(cfg.get("networks", {})) == {"proxy", "backend"}, "no network besides proxy and backend")

# Caddy: on proxy only, at 172.29.1.2, with the alias PUBLIC_HOST (the api reaches its public URL through Caddy).
caddy_nets = services.get("caddy", {}).get("networks", {})
check(list(caddy_nets) == ["proxy"], "caddy is on the proxy network only")
proxy = caddy_nets.get("proxy") or {}
check(proxy.get("ipv4_address") == "172.29.1.2", "caddy has the fixed address 172.29.1.2 on proxy")
check(host in (proxy.get("aliases") or []), "caddy carries the network alias PUBLIC_HOST (" + host + ") on proxy")
check(services.get("caddy", {}).get("environment", {}).get("PUBLIC_HOST") == host, "caddy gets PUBLIC_HOST in its environment")

# The api: both networks, no way around Caddy.
api = services.get("api", {})
check("extra_hosts" not in api, "api has no extra_hosts")
check(set(api.get("networks", {})) == {"proxy", "backend"}, "api is on proxy and backend")
check((api.get("networks", {}).get("backend") or {}).get("ipv4_address") == "172.29.0.2", "api has the fixed address 172.29.0.2 on backend")
check(len(api.get("networks", {}).get("proxy") or {}) == 0 or "aliases" not in api["networks"]["proxy"],
      "api carries no network alias on proxy")
others = [n for n, s in services.items() if n != "api" and "extra_hosts" in s]
check(not others, "no other service has extra_hosts" + (": " + ", ".join(others) if others else ""))

# Images: caddy, db, api, migrate and worker by digest; the decoder alone by the moving :<semver> tag.
decoders = ("decoder-interactive", "decoder-general")
for name, svc in services.items():
    image = svc.get("image", "")
    if name in decoders:
        found = re.fullmatch(r"ghcr\.io/zxsanny/sunnycloud-decoder:([0-9A-Za-z][0-9A-Za-z._-]*)", image)
        check(bool(found) and found.group(1) != "latest", name + ": image " + image + " is the decoder at a version tag (the one image without a digest)")
    else:
        check(re.search(r"@sha256:[0-9a-f]{64}$", image) is not None, name + ": image " + image + " is pinned by digest")

# The outline: one-shot migrate, decoders cut off from every network and restarted by Compose.
check(services.get("migrate", {}).get("restart") == "no", "migrate is one-shot (restart: no)")
check(services.get("migrate", {}).get("networks", {}).keys() == {"backend"}, "migrate is on backend only")
for name in decoders:
    svc = services.get(name, {})
    check(svc.get("network_mode") == "none" and not svc.get("networks"), name + ": network_mode none")
    check(svc.get("restart") == "unless-stopped", name + ": restart unless-stopped")
check(services.get("api", {}).get("depends_on", {}).get("migrate", {}).get("condition") == "service_completed_successfully",
      "api waits for migrate to complete")
sys.exit(1 if bad else 0)
' "$HOST" "$DIGEST" <<<"$cfg" || fail "release compose properties"

# Without PUBLIC_HOST the file must not load (the alias and Caddy's site name need it).
without_host=()
for entry in "${DUMMY[@]}"; do [[ "$entry" == PUBLIC_HOST=* ]] || without_host+=("$entry"); done
if out="$(compose_config "${without_host[@]}" 2>&1)"; then fail "the file loads without PUBLIC_HOST"; else pass "refused without PUBLIC_HOST: ${out##*: }"; fi
finish
