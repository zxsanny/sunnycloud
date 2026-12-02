#!/usr/bin/env bash
# AZ-4448: the rig bundle (deploy/rig/) is consistent, and its scripts behave. Static where it can be, and a run of the
# scripts against FAKES where it cannot (no rig, no container is touched):
#   1. the scripts parse (bash -n, shellcheck when installed), contain no sudo and no hidden stderr, make every ssh call through
#      one function with BatchMode and ConnectTimeout=10;
#   2. `docker compose -f deploy/compose.yml -f deploy/rig/compose.rig.yml --env-file rig.env.example config` (config only,
#      nothing is pulled or started) has the documented properties: Caddy published on 127.0.0.1 only, no `ports:` anywhere
#      else, the seccomp profile on both decoders, volumes-init, local image tags and no `latest`, the secret files of
#      rig-secrets.sh, blobs and scratch on the big disks, the env file reaching the services;
#   3. rig.env.example names only settings the server knows, and holds no secret value;
#   4. the nginx vhost: streaming uploads, WebSocket upgrade, the client address only from Cloudflare's ranges, the same edge
#      port as rig.env;
#   5. rig-secrets.sh run twice: the second run creates nothing, no value is printed, nothing is overwritten (AC3);
#   6. rig-deploy.sh against a fake ssh and a fake docker in a temp folder: init, preflight, deploy (detached build, watcher),
#      a second deploy that reuses the images, a second release, rollback, a failing build; the watcher's STALLED, DEAD and
#      unreachable verdicts. The fake ssh is the RIG_SSH of the script: the real ssh is never called.
# Seeded copies prove the checks can fail: RIG_COMPOSE=<override copy>, RIG_ENV_EXAMPLE=<env copy>, RIG_VHOST=<vhost copy>.
# Needs: docker compose (config only), python3, openssl, git, curl is faked. Values below are dummies, never secrets.
# shellcheck disable=SC2016 # the grep patterns and the fake scripts are single-quoted on purpose
set -euo pipefail
# shellcheck source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

RIG_DIR="$REPO_ROOT/deploy/rig"
COMPOSE_BASE="$REPO_ROOT/deploy/compose.yml"
RIG_COMPOSE="${RIG_COMPOSE:-$RIG_DIR/compose.rig.yml}"
RIG_ENV_EXAMPLE="${RIG_ENV_EXAMPLE:-$RIG_DIR/rig.env.example}"
RIG_VHOST="${RIG_VHOST:-$RIG_DIR/nginx-drive.zxsanny.com.conf}"
SCRIPTS=("$RIG_DIR/rig-deploy.sh" "$RIG_DIR/rig-secrets.sh" "$REPO_ROOT/deploy/tests/check-rig-bundle.sh")
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_SYSTEM=/dev/null

for f in "$RIG_COMPOSE" "$RIG_ENV_EXAMPLE" "$RIG_VHOST" "$RIG_DIR/Caddyfile.rig" "${SCRIPTS[@]}"; do
  [[ -f "$f" ]] || { fail "$f does not exist"; finish; }
done

# ---- 1. the scripts -----------------------------------------------------------------------------------------------------
for s in "${SCRIPTS[@]}"; do
  if bash -n "$s"; then pass "bash -n ${s#"$REPO_ROOT"/}"; else fail "bash -n ${s#"$REPO_ROOT"/}"; fi
  lines="$(wc -l <"$s")"
  if [[ "$lines" -le 500 ]]; then pass "${s##*/}: $lines lines (cap 500)"; else fail "${s##*/}: $lines lines, over 500"; fi
done
if command -v shellcheck >/dev/null; then
  if shellcheck -x -P SCRIPTDIR "${SCRIPTS[@]}"; then pass "shellcheck on the rig scripts"; else fail "shellcheck on the rig scripts"; fi
else
  pass "shellcheck not installed here: skipped"
fi
for s in "$RIG_DIR/rig-deploy.sh" "$RIG_DIR/rig-secrets.sh"; do
  if grep -nE '^[^#]*\bsudo\b' "$s"; then fail "${s##*/} runs sudo (rig gives the agent none)"; else pass "${s##*/}: no sudo"; fi
  if grep -nE '2>[[:space:]]*/dev/null' "$s"; then fail "${s##*/} hides stderr"; else pass "${s##*/}: no hidden stderr"; fi
done
ssh_calls="$(grep -c '"\$RIG_SSH"' "$RIG_DIR/rig-deploy.sh" || true)"
if [[ "$ssh_calls" == 1 ]] && grep '"\$RIG_SSH"' "$RIG_DIR/rig-deploy.sh" | grep -q 'BatchMode=yes' \
  && grep '"\$RIG_SSH"' "$RIG_DIR/rig-deploy.sh" | grep -q 'ConnectTimeout=10'; then
  pass "one ssh call, with BatchMode=yes and ConnectTimeout=10"
else fail "ssh is called $ssh_calls time(s), or without BatchMode=yes / ConnectTimeout=10"; fi

# ---- 2. compose config of the base file plus the override -----------------------------------------------------------------
TAG=0123456789ab
compose_config() { # compose_config <env file> <override>: the merged file as JSON, in a clean environment
  env -i PATH="$PATH" HOME="${HOME:-/nonexistent}" RIG_TAG="$TAG" RIG_REVISION="${TAG}0123456789abcdef0123456789ab" \
    RIG_BUILD_TIMESTAMP=1764633600 RIG_BUILD_DATE=20251202 \
    timeout 60 docker compose --env-file "$1" -f "$COMPOSE_BASE" -f "$2" config --format json </dev/null
}
secret_names="$(bash "$RIG_DIR/rig-secrets.sh" --list | tr '\n' ' ')"
if ! cfg="$(compose_config "$RIG_ENV_EXAMPLE" "$RIG_COMPOSE" 2>&1)"; then fail "docker compose config does not parse: $cfg"; finish; fi
pass "docker compose config parses (release file plus rig override, rig.env.example)"
printf '%s' "$cfg" >"$work/config.json"
# The same with the shared folder pointing at a temp one that holds the env file, to see the file reach the services.
mkdir -p "$work/shared"
sed "s|^RIG_SHARED_DIR=.*|RIG_SHARED_DIR=$work/shared|" "$RIG_ENV_EXAMPLE" >"$work/shared/.env"
if cfg_env="$(compose_config "$work/shared/.env" "$RIG_COMPOSE" 2>&1)"; then printf '%s' "$cfg_env" >"$work/config-env.json"
else fail "docker compose config with an env file in the shared folder: $cfg_env"; printf '{}' >"$work/config-env.json"; fi

COMPOSE_PY=$(cat <<'PY'
import json, re, sys, os

cfg = json.load(open(sys.argv[1]))
cfg_env = json.load(open(sys.argv[2]))
secret_names, repo = sys.argv[3].split(), sys.argv[4]
bad = []

def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what)
    if not ok:
        bad.append(what)

services = cfg["services"]
check(set(services) == {"caddy", "migrate", "api", "db", "worker", "decoder-interactive", "decoder-general", "volumes-init"},
      "services: the seven of the release file and volumes-init (" + ", ".join(sorted(services)) + ")")

# Caddy: loopback only, on the edge port, plain HTTP inside, no alias for the public name, no extra capability.
caddy = services["caddy"]
ports = caddy.get("ports", [])
edge = [(p.get("host_ip"), p.get("target"), p.get("published")) for p in ports]
check(len(edge) == 1 and edge[0][0] == "127.0.0.1" and edge[0][1] == 8088 and str(edge[0][2]).isdigit() and int(edge[0][2]) >= 1024,
      "caddy publishes exactly one port, on 127.0.0.1 only, to container port 8088 (" + json.dumps(edge) + ")")
others = [n for n, s in services.items() if n != "caddy" and s.get("ports")]
check(not others, "no `ports:` on any other service" + (": " + ", ".join(others) if others else ""))
proxy_net = caddy.get("networks", {})
check(list(proxy_net) == ["proxy"] and (proxy_net["proxy"] or {}).get("ipv4_address") == "172.29.1.2" and not (proxy_net["proxy"] or {}).get("aliases"),
      "caddy: network proxy only, fixed 172.29.1.2, no alias for the public name (" + json.dumps(proxy_net) + ")")
check(not caddy.get("cap_add"), "caddy adds no capability (port 8088 needs none)")
mounts = {v["target"]: v for v in caddy.get("volumes", [])}
check(mounts.get("/etc/caddy/Caddyfile", {}).get("source", "").endswith("/deploy/rig/Caddyfile.rig") and mounts["/etc/caddy/Caddyfile"].get("read_only"),
      "caddy mounts deploy/rig/Caddyfile.rig read-only as its Caddyfile")
check("curl" in " ".join(caddy.get("healthcheck", {}).get("test", [])) and ":8088" in " ".join(caddy["healthcheck"]["test"]),
      "caddy's health probe asks its plain-HTTP port")

# Images: built locally with a commit tag, or pinned by digest; never `latest`.
want = {"api": "api", "migrate": "api", "worker": "worker", "decoder-interactive": "decoder", "decoder-general": "decoder"}
for name, svc in services.items():
    image = svc["image"]
    if name in want:
        check(image == "sunnycloud-" + want[name] + ":" + sys.argv[5], name + ": local image " + image + " (commit tag)")
        b = svc.get("build", {})
        check(b.get("dockerfile") == "deploy/docker/" + want[name] + ".Dockerfile" and b.get("args", {}).get("REVISION") and b["args"].get("VERSION"),
              name + ": built from deploy/docker/" + want[name] + ".Dockerfile with VERSION and REVISION")
        if want[name] == "decoder":
            check(b["args"].get("BUILD_TIMESTAMP") == "1764633600" and b["args"].get("BUILD_DATE") == "20251202", name + ": decoder build time args")
    else:
        check(re.search(r"@sha256:[0-9a-f]{64}$", image) is not None, name + ": " + image + " is pinned by digest")
check(not [s["image"] for s in services.values() if s["image"].endswith(":latest") or ":" not in s["image"].split("@")[0].rsplit("/", 1)[-1]],
      "no image on `latest` or without a tag")

# Seccomp on both decoders, from a file that exists; nobody else carries a profile.
for name in ("decoder-interactive", "decoder-general"):
    opts = services[name].get("security_opt", [])
    profile = [o[len("seccomp="):] for o in opts if o.startswith("seccomp=")]
    path = os.path.normpath(os.path.join(repo, "deploy", profile[0])) if profile else ""
    check(len(profile) == 1 and path == os.path.join(repo, "deploy/seccomp/decoder.json") and os.path.isfile(path)
          and "no-new-privileges:true" in opts, name + ": security_opt has no-new-privileges and the profile deploy/seccomp/decoder.json (" + json.dumps(opts) + ")")
check(not [n for n, s in services.items() if "decoder" not in n and any(o.startswith("seccomp=") for o in s.get("security_opt", []))],
      "no profile on the other services")

# volumes-init: root one-shot, only CHOWN and FOWNER, no network, the volumes the services run as other uids on.
init = services["volumes-init"]
check(init.get("user") == "0:0" and init.get("restart") == "no" and init.get("network_mode") == "none" and sorted(init.get("cap_add", [])) == ["CHOWN", "FOWNER"]
      and init.get("cap_drop") == ["ALL"], "volumes-init: one-shot, root, no network, ALL dropped, CHOWN and FOWNER added")
targets = {v["target"] for v in init.get("volumes", [])}
check(targets == {"/v/blobs", "/v/sock-interactive", "/v/sock-general", "/v/scratch-general"}, "volumes-init mounts blobs, both socket volumes and the scratch")
for name in ("api", "worker", "decoder-interactive", "decoder-general"):
    check(services[name].get("depends_on", {}).get("volumes-init", {}).get("condition") == "service_completed_successfully", name + " waits for volumes-init")

# Disks: blobs on the media disk, scratch under /azaion, secrets in the shared folder; no bind outside them but the repository's own files.
blobs = [v for v in services["api"]["volumes"] if v["target"] == "/var/lib/sunnycloud/blobs"]
check(len(blobs) == 1 and blobs[0]["source"].startswith("/azaion-media/sunnycloud/"), "blobs: " + json.dumps([b["source"] for b in blobs]) + " (on /azaion-media/sunnycloud)")
scratch = cfg["volumes"]["scratch_general"]["driver_opts"]["device"]
check(scratch.startswith("/azaion/sunnycloud/"), "scratch of decoder-general: " + scratch + " (on /azaion/sunnycloud)")
binds = [(n, v["source"]) for n, s in services.items() for v in s.get("volumes", []) if v.get("type") == "bind"]
stray = [b for b in binds if not (b[1].startswith("/azaion/sunnycloud/") or b[1].startswith("/azaion-media/sunnycloud/") or b[1].startswith(repo + "/deploy/"))]
check(not stray, "every host path is on /azaion, /azaion-media or in deploy/" + (": " + json.dumps(stray) if stray else ""))
secrets = cfg["secrets"]
check(set(secrets) == set(secret_names), "the compose secrets are the ones rig-secrets.sh creates (" + ", ".join(sorted(secrets)) + ")")
check(all(s["file"] == "/azaion/sunnycloud/shared/secrets/" + n for n, s in secrets.items()), "every secret file is in /azaion/sunnycloud/shared/secrets")

# The env file of the shared folder reaches api, migrate and worker (it is read where required: false would otherwise hide a wrong path).
for name in ("api", "migrate", "worker"):
    env = cfg_env.get("services", {}).get(name, {}).get("environment", {})
    check(env.get("SUNNYCLOUD_PUBLIC_URL") == "https://drive.zxsanny.com" and env.get("SUNNYCLOUD_TRUSTED_PROXIES") == "172.29.1.2/32",
          name + ": the shared .env reaches its environment")
check(cfg["networks"]["proxy"]["ipam"]["config"][0]["subnet"] == "172.29.1.0/24", "the proxy subnet is the one Caddyfile.rig trusts the gateway of (172.29.1.1)")
sys.exit(1 if bad else 0)
PY
)
EDGE_PORT="$(sed -n 's/^RIG_EDGE_PORT=//p' "$RIG_ENV_EXAMPLE")"
if python3 -I -c "$COMPOSE_PY" "$work/config.json" "$work/config-env.json" "$secret_names" "$REPO_ROOT" "$TAG"; then pass "compose properties"; else fail "compose properties"; fi

# ---- 3. rig.env.example ---------------------------------------------------------------------------------------------------
ENV_PY=$(cat <<'PY'
import re, sys

env_file, table_file = sys.argv[1], sys.argv[2]
known = {m.group(1).upper() for m in re.finditer(r"^    ([a-z][a-z0-9_]*): ", open(table_file).read(), re.M)}
lines = [l.rstrip("\n") for l in open(env_file) if re.match(r"^[A-Z][A-Z0-9_]*=", l)]
names = {l.split("=", 1)[0]: l.split("=", 1)[1] for l in lines}
bad = []
unknown = [n for n in names if n.startswith("SUNNYCLOUD_") and n != "SUNNYCLOUD_VERSION" and n[len("SUNNYCLOUD_"):] not in known]
print(("PASS" if not unknown else "FAIL") + " every SUNNYCLOUD_ name is a setting of the server (src/shared/config table)" + (": " + ", ".join(unknown) if unknown else ""))
bad += unknown
secret = [n for n, v in names.items() if re.search(r"(SECRET|TOKEN|PASSWORD|_KEY)", n) and v]
print(("PASS" if not secret else "FAIL") + " no secret value in the example" + (": " + ", ".join(secret) if secret else ""))
bad += secret
need = ["RIG_EDGE_PORT", "RIG_SHARED_DIR", "PUBLIC_HOST", "SUNNYCLOUD_PUBLIC_URL", "SUNNYCLOUD_VERSION", "API_IMAGE_DIGEST", "WORKER_IMAGE_DIGEST", "BLOB_PATH", "SCRATCH_PATH", "SUNNYCLOUD_TRUSTED_PROXIES"]
missing = [n for n in need if n not in names]
print(("PASS" if not missing else "FAIL") + " the variables of the release file and the override are set" + (": " + ", ".join(missing) if missing else ""))
bad += missing
https = names.get("SUNNYCLOUD_PUBLIC_URL", "").startswith("https://") and names.get("SUNNYCLOUD_PUBLIC_URL", "").endswith("//" + names.get("PUBLIC_HOST", "?"))
print(("PASS" if https else "FAIL") + " public URL is https on PUBLIC_HOST")
sys.exit(1 if bad or not https else 0)
PY
)
if python3 -I -c "$ENV_PY" "$RIG_ENV_EXAMPLE" "$REPO_ROOT/src/shared/config/src/table.rs"; then pass "rig.env.example"; else fail "rig.env.example"; fi

# ---- 4. the nginx vhost ---------------------------------------------------------------------------------------------------
VHOST_PY=$(cat <<'PY'
import ipaddress, re, sys

text = open(sys.argv[1]).read()
port = sys.argv[2]
bad = []

def check(ok, what):
    print(("PASS " if ok else "FAIL ") + "vhost: " + what)
    if not ok:
        bad.append(what)

code = "\n".join(l for l in text.splitlines() if not l.lstrip().startswith("#"))
check(code.count("{") == code.count("}"), "braces balance")
proxy = re.findall(r"proxy_pass\s+http://127\.0\.0\.1:(\d+);", code)
check(proxy == [port], "proxy_pass goes to 127.0.0.1:" + port + " (RIG_EDGE_PORT), once (" + ",".join(proxy) + ")")
for directive in ("client_max_body_size 0;", "proxy_request_buffering off;", "proxy_buffering off;", "real_ip_header CF-Connecting-IP;",
                  "proxy_http_version 1.1;", "proxy_set_header Upgrade $http_upgrade;", "proxy_set_header Connection $sunnycloud_connection_upgrade;",
                  "proxy_set_header X-Forwarded-For $remote_addr;", "proxy_set_header Host $host;", "proxy_set_header X-Forwarded-Proto $scheme;"):
    check(directive in code, directive)
check("$proxy_add_x_forwarded_for" not in code and "real_ip_recursive on" not in code, "X-Forwarded-For is replaced, never appended; no recursive real_ip")
check("$connection_upgrade" not in code.replace("$sunnycloud_connection_upgrade", ""), "the map variable is private to this file (no clash with another vhost)")
timeouts = [int(m) for m in re.findall(r"proxy_(?:read|send)_timeout\s+(\d+)s;", code)]
check(len(timeouts) == 2 and min(timeouts) >= 600, "long read and send timeouts (" + ",".join(map(str, timeouts)) + " s)")
check(re.findall(r"server_name\s+([^;]+);", code) == ["drive.zxsanny.com"] * 2, "both servers are for drive.zxsanny.com only")
check(sorted(re.findall(r"ssl_certificate(?:_key)?\s+(\S+);", code)) == ["/etc/letsencrypt/live/drive.zxsanny.com/fullchain.pem", "/etc/letsencrypt/live/drive.zxsanny.com/privkey.pem"],
      "certificate paths are the certbot layout of drive.zxsanny.com")
nets = re.findall(r"set_real_ip_from\s+(\S+);", code)
try:
    parsed = [ipaddress.ip_network(n) for n in nets]
except ValueError:
    parsed = []
check(len(nets) >= 10 and len(parsed) == len(nets) and any(n.version == 4 for n in parsed) and any(n.version == 6 for n in parsed)
      and "173.245.48.0/20" in nets and "2400:cb00::/32" in nets, "set_real_ip_from: " + str(len(nets)) + " valid ranges, IPv4 and IPv6 (Cloudflare's published lists)")
head = text.split("# --- END port-80 server ---")
check(len(head) == 2 and "# --- BEGIN port-80 server" in head[0] and "ssl_certificate" not in head[0].split("# --- BEGIN port-80 server")[1],
      "the port-80 part is a marked block with no certificate (the bootstrap for HTTP-01)")
check(len(head) == 2 and "set_real_ip_from" in head[1] and "set_real_ip_from" not in head[0], "the real-address ranges are in the 443 server")
sys.exit(1 if bad else 0)
PY
)
if python3 -I -c "$VHOST_PY" "$RIG_VHOST" "$EDGE_PORT"; then pass "nginx vhost"; else fail "nginx vhost"; fi

# ---- 5. rig-secrets.sh run twice (AC3) -----------------------------------------------------------------------------------
sec="$work/secrets-run"
mkdir -p "$sec"
cp "$RIG_ENV_EXAMPLE" "$sec/.env"
printf 'dummy-oidc-client-id-0001\n' >"$work/id"
printf 'dummy-oidc-client-secret-0002\n' >"$work/secret"
run_secrets() { RIG_SHARED_DIR="$sec" bash "$RIG_DIR/rig-secrets.sh" --oidc-id-file "$work/id" --oidc-secret-file "$work/secret" </dev/null; }
out1="$(run_secrets 2>&1)"
sum1="$(cd "$sec" && cat secrets/* .env | sha256sum)"
out2="$(run_secrets 2>&1)"
sum2="$(cd "$sec" && cat secrets/* .env | sha256sum)"
printf '%s\n' "$out1" >"$work/out1"
printf '%s\n' "$out2" >"$work/out2"
SECRETS_PY=$(cat <<'PY'
import os, re, stat, sys

sec, out1, out2, names = sys.argv[1], open(sys.argv[2]).read(), open(sys.argv[3]).read(), sys.argv[4].split()
bad = []

def check(ok, what):
    print(("PASS " if ok else "FAIL ") + "rig-secrets: " + what)
    if not ok:
        bad.append(what)

def read(name):
    return open(os.path.join(sec, "secrets", name), "rb").read()

check(len(re.findall(r"^created ", out1, re.M)) == len(names) and "filled  SUNNYCLOUD_OIDC_CLIENT_ID" in out1, "first run creates all " + str(len(names)) + " files and fills the client id")
check("created" not in out2 and "filled" not in out2 and len(re.findall(r"^kept ", out2, re.M)) == len(names) + 1, "second run creates nothing (every name kept)")
check(all(stat.S_IMODE(os.stat(os.path.join(sec, "secrets", n)).st_mode) == 0o444 for n in names) and stat.S_IMODE(os.stat(os.path.join(sec, "secrets")).st_mode) == 0o700,
      "files 0444 (the containers' uids read them), folder 0700")
check(len(read("master_key")) == 32, "master_key is 32 random bytes")
check(read("master_key_file") == b"/run/secrets/master_key", "master_key_file holds the path the api container sees")
check(re.fullmatch(rb"postgres://sunnycloud_migrator:[0-9a-f]{48}@db:5432/sunnycloud", read("db_migrator_url")) is not None
      and re.fullmatch(rb"postgres://sunnycloud:[0-9a-f]{48}@db:5432/sunnycloud", read("db_api_url")) is not None
      and read("db_api_url") != read("db_migrator_url"), "the two database URLs name their roles on host db, with their own passwords")
check(re.fullmatch(rb"[0-9a-f]{64}", read("share_grant_key")) is not None and re.fullmatch(rb"[0-9a-f]{48}", read("worker_api_token")) is not None, "share_grant_key is 64 hex, worker_api_token 48 hex")
check(read("setup_token") == b"" and read("provider_github_client_secret") == b"", "the optional secrets are empty files")
check(read("provider_oidc_client_secret") == b"dummy-oidc-client-secret-0002", "the OIDC secret came from the file, without its newline")
env = open(os.path.join(sec, ".env")).read()
check("SUNNYCLOUD_OIDC_CLIENT_ID=dummy-oidc-client-id-0001\n" in env and env.count("SUNNYCLOUD_OIDC_CLIENT_ID=") == 1, "the client id is in .env, once")
printed = out1 + out2
values = [read(n).decode(errors="replace") for n in names if n != "master_key"] + ["dummy-oidc-client-id-0001", "dummy-oidc-client-secret-0002"]
check(not [v for v in values if len(v) >= 8 and v in printed], "no secret value appears in the output")
sys.exit(1 if bad else 0)
PY
)
if python3 -I -c "$SECRETS_PY" "$sec" "$work/out1" "$work/out2" "$secret_names"; then pass "rig-secrets.sh run twice"; else fail "rig-secrets.sh run twice"; fi
if [[ "$sum1" == "$sum2" ]]; then pass "the second run changed no file"; else fail "the second run changed a file"; fi
if RIG_SHARED_DIR="$work/secrets-missing" bash "$RIG_DIR/rig-secrets.sh" --oidc-id-file "$work/none" </dev/null >"$work/neg.out" 2>&1; then fail "a missing id file was accepted"; else pass "a missing id file is refused"; fi

# ---- 6. rig-deploy.sh against a fake rig ----------------------------------------------------------------------------------
fake="$work/fake"
mkdir -p "$fake/bin" "$fake/state/images" "$fake/state/dockerroot"
cat >"$fake/bin/ssh" <<'FAKE'
#!/usr/bin/env bash
# The fake rig: runs the remote command locally, in the sandbox the check set up (PATH has the fake docker, curl and ss).
while [[ "$1" == -o ]]; do shift 2; done
shift
exec bash -c "$1"
FAKE
cat >"$fake/bin/docker" <<'FAKE'
#!/usr/bin/env bash
set -euo pipefail
S="$FAKE_STATE"
echo "docker $*" >>"$S/calls"
if [[ "$1" == info ]]; then if [[ "$*" == *ServerVersion* ]]; then echo 29.7.0; else echo "$S/dockerroot"; fi; exit 0; fi
if [[ "$1" == images ]]; then if [[ -f "$S/images/$3" ]]; then echo "id-$3"; fi; exit 0; fi
if [[ "$1" == ps ]]; then exit 0; fi
shift
sub=""
for a in "$@"; do if [[ "$a" == version || "$a" == build || "$a" == up || "$a" == ps || "$a" == logs ]]; then sub="$a"; break; fi; done
if [[ "$sub" == version ]]; then echo 5.5.0
elif [[ "$sub" == build ]]; then
  svc="${*: -1}"
  for i in 1 2 3; do echo "#$i building $svc step $i"; sleep 1; done
  if [[ -n "${FAKE_BUILD_FAIL:-}" ]]; then echo "ERROR: fake build failure"; exit 1; fi
  img=sunnycloud-api; if [[ "$svc" == worker ]]; then img=sunnycloud-worker; elif [[ "$svc" == decoder-general ]]; then img=sunnycloud-decoder; fi
  touch "$S/images/$img:$RIG_TAG"
elif [[ "$sub" == up ]]; then echo "$RIG_TAG" >"$S/running"
elif [[ "$sub" == ps ]]; then
  for s in caddy db api worker decoder-interactive decoder-general; do echo "$s|running|healthy|0"; done
  echo "migrate|exited||0"; echo "volumes-init|exited||0"
else echo "log line of $RIG_TAG"; fi
FAKE
cat >"$fake/bin/curl" <<'FAKE'
#!/usr/bin/env bash
if [[ "$*" == *" -D "* ]]; then echo "content-security-policy: default-src 'self'"; else echo "200 text/html"; fi
FAKE
printf '#!/usr/bin/env bash\nexit 0\n' >"$fake/bin/ss"
chmod +x "$fake/bin/"*
# A throw-away repository with the three files the script reads from its checkout, and four commits to deploy.
repo="$work/repo"
mkdir -p "$repo/deploy/rig"
cp "$RIG_DIR/rig-deploy.sh" "$RIG_DIR/rig-secrets.sh" "$RIG_ENV_EXAMPLE" "$repo/deploy/rig/"
mv "$repo/deploy/rig/$(basename "$RIG_ENV_EXAMPLE")" "$repo/deploy/rig/rig.env.example" 2>/dev/null || true
git -C "$repo" init --quiet
for n in 1 2 3 4; do
  printf '%s\n' "$n" >"$repo/marker"
  git -C "$repo" add -A
  git -C "$repo" -c user.name=check -c user.email=check@example.org -c commit.gpgsign=false commit --quiet -m "commit $n"
done
sha_of() { git -C "$repo" rev-parse "HEAD~$1"; }
SHA_A="$(sha_of 3)"; SHA_B="$(sha_of 2)"; SHA_C="$(sha_of 1)"
rig() { # rig <args...>: the script of the throw-away repository, against the fake rig
  PATH="$fake/bin:$PATH" FAKE_STATE="$fake/state" RIG_SSH="$fake/bin/ssh" RIG_ROOT="$work/rig/azaion/sunnycloud" RIG_MEDIA="$work/rig/media/sunnycloud" \
    RIG_POLL_SECONDS=1 RIG_MIN_FREE_GIB=0 RIG_HEALTH_TIMEOUT=30 timeout 300 bash "$repo/deploy/rig/rig-deploy.sh" "$@" </dev/null 2>&1
}
shared="$work/rig/azaion/sunnycloud/shared"
expect() { # expect <name> <want exit> <output file> <pattern>... : exit status of the last `rig` run and patterns of its output
  local name="$1" want="$2" file="$3" pattern
  shift 3
  if [[ "$RIG_RC" -ne "$want" ]]; then fail "$name: exit $RIG_RC, wanted $want"; sed 's/^/    /' "$file" >&2; return 0; fi
  for pattern in "$@"; do
    if ! grep -F -- "$pattern" "$file" >/dev/null; then fail "$name: output lacks '$pattern'"; sed 's/^/    /' "$file" >&2; return 0; fi
  done
  pass "$name"
}
run() { RIG_RC=0; rig "$@" >"$work/run.out" || RIG_RC=$?; }

run init --oidc-id-file "$work/id" --oidc-secret-file "$work/secret"
expect "fake rig: init creates the folders, the env file and the secrets" 0 "$work/run.out" "created shared/.env" "created master_key" "filled  SUNNYCLOUD_OIDC_CLIENT_ID"
if [[ ! -e "$shared/incoming/oidc_client_id" && ! -e "$shared/incoming/oidc_client_secret" ]]; then pass "fake rig: the uploaded OIDC files are removed after use"; else fail "fake rig: OIDC files left in incoming/"; fi
if ! grep -F -e dummy-oidc "$work/run.out" >/dev/null; then pass "fake rig: init prints no value"; else fail "fake rig: init printed a value"; fi
run init
expect "fake rig: a second init creates nothing" 0 "$work/run.out" "kept    shared/.env" "kept    master_key"
if ! grep -E '^(created|filled)' "$work/run.out" >/dev/null; then pass "fake rig: no created/filled line the second time"; else fail "fake rig: second init created something"; fi
run preflight
expect "fake rig: preflight passes" 0 "$work/run.out" "PASS docker 29.7.0" "PASS edge port $EDGE_PORT is free" "PASS secret master_key present"
run deploy "$SHA_A"
expect "fake rig: deploy builds detached, watches, ups, waits, probes, records" 0 "$work/run.out" "STARTED" "PROGRESSING" "DONE after" "all 8 services are up and healthy" "probe 127.0.0.1:$EDGE_PORT/api/v1/server-info -> 200" "deployed ${SHA_A:0:12}"
if [[ "$(<"$shared/last-good")" == "$SHA_A" && -f "$work/rig/azaion/sunnycloud/logs/build-${SHA_A:0:12}.exit" && "$(<"$work/rig/azaion/sunnycloud/logs/build-${SHA_A:0:12}.exit")" == 0 ]]; then
  pass "fake rig: last-good and the exit-code file are written"; else fail "fake rig: last-good or the exit-code file is wrong"; fi
run deploy "$SHA_A"
expect "fake rig: the same SHA again reuses the release and the images" 0 "$work/run.out" "is already on rig" "build skipped" "deployed ${SHA_A:0:12}"
run deploy "$SHA_B"
expect "fake rig: a second release builds and becomes last-good" 0 "$work/run.out" "DONE after" "deployed ${SHA_B:0:12}"
if [[ "$(<"$shared/last-good")" == "$SHA_B" && "$(<"$shared/previous-good")" == "$SHA_A" ]]; then pass "fake rig: last-good is B, previous-good is A"; else fail "fake rig: last-good/previous-good wrong"; fi
run rollback
expect "fake rig: rollback re-ups the previous release without building" 0 "$work/run.out" "rollback to ${SHA_A:0:12}" "rolled back to ${SHA_A:0:12}"
if [[ "$(<"$fake/state/running")" == "${SHA_A:0:12}" && "$(<"$shared/last-good")" == "$SHA_A" ]]; then pass "fake rig: the stack runs release A again"; else fail "fake rig: rollback did not bring A back"; fi
run rollback 0000000000000000000000000000000000000000
expect "fake rig: rollback to a release that is not on rig is refused" 1 "$work/run.out" "is not on rig"
FAKE_BUILD_FAIL=1 run deploy "$SHA_C"
expect "fake rig: a failing build stops the deploy and names the failure" 1 "$work/run.out" "FAILED (exit 1)" "ERROR: fake build failure" "nothing was changed on the running stack"
if [[ "$(<"$fake/state/running")" == "${SHA_A:0:12}" && "$(<"$shared/last-good")" == "$SHA_A" ]]; then pass "fake rig: the running stack and last-good are untouched by the failed build"; else fail "fake rig: failed build changed the stack"; fi
run status
expect "fake rig: status shows the releases and the probes" 0 "$work/run.out" "last-good: $SHA_A" "previous-good: $SHA_B" "probe 127.0.0.1"

# The watcher's verdicts, over canned polls (a fake ssh that prints one line).
cat >"$fake/bin/tick-ssh" <<'FAKE'
#!/usr/bin/env bash
if [[ "$FAKE_TICK" == fail ]]; then exit 255; fi
echo "$FAKE_TICK"
FAKE
chmod +x "$fake/bin/tick-ssh"
watch_rc() { # watch_rc <FAKE_TICK>: the exit status of watch_build over that poll answer
  local rc=0
  (FAKE_TICK="$1" RIG_SSH="$fake/bin/tick-ssh" RIG_POLL_SECONDS=0 RIG_STALL_TICKS=3 bash -c 'source "$1"; watch_build "$2"' _ "$repo/deploy/rig/rig-deploy.sh" "$SHA_A" >"$work/watch.out" 2>&1) || rc=$?
  printf '%s' "$rc"
}
watch_expect() { # watch_expect <name> <want exit> <word in the output> <FAKE_TICK>
  local got
  got="$(watch_rc "$4")"
  if [[ "$got" == "$2" ]] && grep -F -- "$3" "$work/watch.out" >/dev/null; then pass "watcher: $1 (exit $2)"; else fail "watcher: $1: exit $got, wanted $2 with '$3'"; fi
}
watch_expect "no new output for 3 polls is STALLED" 3 STALLED 'STATE running EXIT - SIZE 100 AGE 5 LAST same line'
watch_expect "no process and no exit file is DEAD" 4 DEAD 'STATE dead EXIT - SIZE 0 AGE 0 LAST '
watch_expect "an exit file with 0 is DONE" 0 DONE 'STATE exited EXIT 0 SIZE 9 AGE 1 LAST done'
watch_expect "an exit file with 2 is FAILED" 1 FAILED 'STATE exited EXIT 2 SIZE 9 AGE 1 LAST boom'
watch_expect "an unreachable rig is reported, then given up after 10 polls" 5 "poll failed" fail
finish
