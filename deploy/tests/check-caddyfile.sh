#!/usr/bin/env bash
# AZ-4021: the release Caddyfile (deploy/compose/Caddyfile) is valid in the pinned Caddy image and its adapted JSON has
# the documented edge properties (containerization.md, "Caddyfile (structure)"), with the web app's CSP equal to the
# string of deploy/compose/csp.txt (16_web_app/description.md section 5) and compression on the web app route only
# (AZ-4420). The CSP copies in Caddyfile.mvp and the edge suite (edgekit.py) are checked equal to csp.txt too.
# The live MVP file (Caddyfile.mvp, AZ-4442) has its own adapted-config checks: the same raw-URI /api matchers as the
# release file, the 60 s response header timeout on the realtime route, one CSP and `encode zstd gzip` on the web route
# only; its host, TLS and upstream wiring stay its own. MVP_CADDYFILE overrides it (a seeded copy proves they can fail).
# The rig file (deploy/rig/Caddyfile.rig, AZ-4448) is checked the same way: the release routing and hardening, plain HTTP on
# 8088 with no TLS and no ACME, the client address from nginx through `trusted_proxies`. RIG_CADDYFILE overrides it.
# Needs: docker, python3. No network: the containers run with none.
set -euo pipefail
# shellcheck source=lib.sh
source "$(dirname "${BASH_SOURCE[0]}")/lib.sh"

# The caddy image as the test stack pins it (tests/compose.test.yml; the release compose file is deploy/compose.yml (AZ-4447), pinned by check-release-compose.sh).
CADDY_IMAGE="$(awk '$1 == "image:" && $2 ~ /^caddy:/ {print $2; exit}' "$REPO_ROOT/tests/compose.test.yml")"
if [[ "$CADDY_IMAGE" != caddy:*@sha256:* ]]; then
  printf 'FAIL no caddy image pinned by digest in tests/compose.test.yml (found %s)\n' "${CADDY_IMAGE:-nothing}" >&2
  exit 1
fi
# CADDYFILE overrides the file (a seeded copy proves the checks can fail).
CADDYFILE="${CADDYFILE:-$REPO_ROOT/deploy/compose/Caddyfile}"
MVP_CADDYFILE="${MVP_CADDYFILE:-$REPO_ROOT/deploy/compose/Caddyfile.mvp}"
RIG_CADDYFILE="${RIG_CADDYFILE:-$REPO_ROOT/deploy/rig/Caddyfile.rig}"
# The web app's policy has one source, deploy/compose/csp.txt (16_web_app/description.md section 5). The release
# Caddyfile is compared as adapted JSON below; the other copies are compared as text (check_csp_copy).
CSP_FILE="$REPO_ROOT/deploy/compose/csp.txt"
CSP="$(<"$CSP_FILE")"
HOST="sunnycloud.test"

caddy_of() { # caddy_of <Caddyfile> <env args...> -- <caddy args...>
  local file="$1" env=()
  shift
  while [[ "$1" != -- ]]; do env+=(-e "$1"); shift; done
  shift
  timeout 120 docker run --rm --network none "${env[@]}" -v "$file:/etc/caddy/Caddyfile:ro" "$CADDY_IMAGE" \
    caddy "$@" --config /etc/caddy/Caddyfile --adapter caddyfile </dev/null
}
caddy() { caddy_of "$CADDYFILE" "$@"; }

# The other copies of the policy: the live MVP Caddyfile and the edge suite's expectation (its container has no deploy/
# folder, so it cannot read csp.txt). Each sets exactly one policy, and it is the source's.
check_csp_copy() { # check_csp_copy <file> <regex of the line that sets the policy>
  local file="$1" lines
  mapfile -t lines < <(grep -E "$2" "$file" || true) # no match is the failure reported below
  if [[ ${#lines[@]} -eq 1 && "${lines[0]}" == *"\"$CSP\""* ]]; then pass "$file carries the policy of csp.txt"
  else fail "$file: ${#lines[@]} policy line(s), or not equal to deploy/compose/csp.txt"; fi
}
if [[ -n "$CSP" ]]; then pass "csp.txt holds the policy"; else fail "deploy/compose/csp.txt is empty"; fi
check_csp_copy "$MVP_CADDYFILE" '^[[:space:]]*header[[:space:]]+>?Content-Security-Policy[[:space:]]'
check_csp_copy "$RIG_CADDYFILE" '^[[:space:]]*header[[:space:]]+>?Content-Security-Policy[[:space:]]'
check_csp_copy "$REPO_ROOT/tests/consumer/suites/edge/edgekit.py" '^SPA_CSP[[:space:]]*='

# The routing checks both files share: the /api matchers read the raw URI and send every sample to the route the API
# gives it. Python source, put in front of each check program below; `check` is the program's reporter.
ROUTING_PY=$(cat <<'PY'
import re

def route_checks(check, matchers):
    names = [m[0].get("expression", {}).get("name") if m else None for m in matchers]
    check(names == ["realtime", "api", None], "routes in order: realtime, /api, everything else")
    check(all(not m or list(m[0]) == ["expression"] for m in matchers), "the /api routes match by expression only (no path matcher)")
    patterns = []
    for m in matchers[:2]:
        found = re.fullmatch(r"\{http\.request\.uri\}\.matches\(\"(.*)\"\)", m[0].get("expression", {}).get("expr", "")) if m else None
        patterns.append(re.compile(found.group(1)) if found else None)
    check(all(patterns), "each /api matcher is a regular expression on the raw request URI")

    # The API decides on the raw path, case-sensitively (11_http_api registry/mount.rs public_fallback: /api or a path
    # under /api/; the realtime route is the exact path /api/v1/realtime). Caddy must route every URI the same way, or
    # a web app answer would miss the policy.
    def api_route(uri):
        path = uri.split("?", 1)[0]
        if path == "/api/v1/realtime":
            return "realtime"
        return "api" if path == "/api" or path.startswith("/api/") else "web app"

    def caddy_route(uri):
        for name, pattern in zip(("realtime", "api"), patterns):
            if pattern and pattern.search(uri):
                return name
        return "web app"

    SAMPLES = ["/", "/files/x", "/s/token", "/api", "/api/", "/api?x=1", "/api/v1/x", "/api/v1/x?y=/api", "/API/v1/x", "/Api",
               "/%61pi/v1/x", "//api/v1/x", "/api%2fv1", "/apix", "/api.json", "/files/api/x", "/api/v1/realtime",
               "/api/v1/realtime?x=1", "/api/v1/realtime/", "/api/v1/realtimex", "/API/v1/realtime", "/api/v1/realtim%65"]
    differ = {uri: (caddy_route(uri), api_route(uri)) for uri in SAMPLES if caddy_route(uri) != api_route(uri)}
    check(not differ, "every sample URI takes the route the API gives it: " + (json.dumps(differ) if differ else "all agree"))
    return patterns
PY
)

check_adapted() { # check_adapted <expected issuer module> <adapted json>
  python3 -I -c "$ROUTING_PY"'
import json, re, sys

issuer, csp, host = sys.argv[1], sys.argv[2], sys.argv[3]
cfg = json.loads(sys.stdin.read())
bad = []

def check(ok, what):
    print(("PASS " if ok else "FAIL ") + what)
    if not ok:
        bad.append(what)

def walk(node):
    if isinstance(node, dict):
        yield node
        for value in node.values():
            yield from walk(value)
    elif isinstance(node, list):
        for value in node:
            yield from walk(value)

check(cfg.get("admin", {}).get("disabled") is True, "admin API off")
servers = cfg["apps"]["http"]["servers"]
check(len(servers) == 1, "one HTTPS server (the HTTP redirect server is automatic)")
server = next(iter(servers.values()))
check(server.get("listen") == [":443"], "listens on :443 only")
check(server.get("protocols") == ["h1", "h2"], "client protocols h1 and h2, no h3")
policies = [p for p in server.get("tls_connection_policies", []) if p.get("match", {}).get("sni") == [host]]
check(len(policies) == 1 and policies[0].get("protocol_min") == "tls1.3"
      and policies[0].get("protocol_max", "tls1.3") == "tls1.3", "TLS 1.3 only for " + host)
check(server.get("automatic_https", {}).get("disable_redirects") is not True, "port 80 redirects to HTTPS")

site = server["routes"]
check(len(site) == 1 and site[0]["match"] == [{"host": [host]}], "one site, for PUBLIC_HOST")
routes = site[0]["handle"][0]["routes"]
body = [h for r in routes for h in r.get("handle", []) if h.get("handler") == "request_body"]
check(len(body) == 1 and body[0].get("max_size", 0) >= 64 * 2**30, "request body limit at least 64 GiB")

handles = [r for r in routes if r.get("group")]
matchers = [r.get("match") for r in handles]
patterns = route_checks(check, matchers)
proxies = [[h for h in walk(r) if h.get("handler") == "reverse_proxy"] for r in handles]
check(all(len(p) == 1 for p in proxies), "each route has one reverse_proxy")
for name, (proxy,), h2c in zip(("realtime", "api", "web app"), proxies, (False, True, True)) if all(len(p) == 1 for p in proxies) else ():
    check([u["dial"] for u in proxy["upstreams"]] == ["api:8080"], name + ": upstream is the public listener api:8080")
    check(proxy.get("flush_interval") == -1, name + ": no response buffering")
    headers = proxy.get("headers", {}).get("request", {})
    check(headers.get("set", {}).get("X-Forwarded-For") == ["{http.request.remote.host}"]
          and "X-Forwarded-For" not in headers.get("add", {}), name + ": X-Forwarded-For replaced by the peer address")
    transport = proxy.get("transport", {})
    check(transport.get("response_header_timeout") == 60 * 10**9, name + ": response header timeout 60 s")
    if h2c:
        check(transport.get("versions") == ["h2c"], name + ": h2c to the API")
    else:
        check("h2c" not in transport.get("versions", []), name + ": HTTP/1.1 to the API (an Upgrade cannot cross h2c)")

header_handlers = [h for h in walk(cfg) if h.get("handler") == "headers"]
csp_sets = [h for h in header_handlers if "Content-Security-Policy" in h.get("response", {}).get("set", {})]
check(len(csp_sets) == 1 and csp_sets[0]["response"]["set"]["Content-Security-Policy"] == [csp],
      "one CSP, equal to 16 section 5")
check(len(csp_sets) == 1 and csp_sets[0]["response"].get("deferred") is True,
      "the CSP replaces an upstream value (deferred set)")
check(any(h is csp_sets[0] for h in walk(handles[2])) if csp_sets else False, "the CSP is on the web app route only")
# AZ-4420: the web app answers are compressed; /api answers and the WebSocket never are.
encodes = [h for h in walk(cfg) if h.get("handler") == "encode"]
check(len(encodes) == 1 and set(encodes[0].get("encodings", {})) == {"zstd", "gzip"}, "one encode handler, zstd and gzip")
check(len(encodes) == 1 and any(h is encodes[0] for h in walk(handles[2])), "the encode handler is on the web app route")
check(not [h for r in handles[:2] for h in walk(r) if h.get("handler") == "encode"], "no encode on the realtime or /api routes")
# One route chain: the answer reaches the client through both the encoder and the deferred CSP set, so a compressed
# answer keeps the policy; the API headers (HSTS, nosniff, Referrer-Policy) pass through the encoder untouched.
chain = [h["handler"] for h in walk(handles[2]) if h.get("handler") in ("encode", "headers", "reverse_proxy")]
check(chain == ["encode", "headers", "reverse_proxy"] or chain == ["headers", "encode", "reverse_proxy"],
      "web app route: encoder and CSP both sit in front of the proxied answer (" + ", ".join(chain) + ")")
fixed = ("Strict-Transport-Security", "X-Content-Type-Options", "Referrer-Policy", "Alt-Svc")
check(not [h for h in header_handlers for f in fixed if f in json.dumps(h)], "HSTS, nosniff, Referrer-Policy stay the API\x27s; no Alt-Svc")
dials = [u["dial"] for h in walk(cfg) if h.get("handler") == "reverse_proxy" for u in h["upstreams"]]
check(not [d for d in dials if not d.endswith(":8080")], "no route to :8081, :9090 or :9091")

issuers = [i["module"] for p in cfg["apps"]["tls"]["automation"]["policies"] for i in p.get("issuers", [])]
check(issuers == [issuer], "certificate issuer " + issuer)
sys.exit(1 if bad else 0)
' "$1" "$CSP" "$HOST" <<<"$2"
}

# The live MVP edge (Caddyfile.mvp): one host, the API on 127.0.0.1:8080, the web app served from a folder. It takes the
# release file's hardening (AZ-4442) and keeps its own TLS and upstream wiring.
check_mvp_adapted() { # check_mvp_adapted <adapted json>
  python3 -I -c "$ROUTING_PY"'
import json, sys

csp, host = sys.argv[1], sys.argv[2]
cfg = json.loads(sys.stdin.read())
bad = []

def check(ok, what):
    print(("PASS " if ok else "FAIL ") + "mvp: " + what)
    if not ok:
        bad.append(what)

def walk(node):
    if isinstance(node, dict):
        yield node
        for value in node.values():
            yield from walk(value)
    elif isinstance(node, list):
        for value in node:
            yield from walk(value)

check(cfg.get("admin", {}).get("disabled") is True, "admin API off")
server = next(iter(cfg["apps"]["http"]["servers"].values()))
routes = server["routes"][0]["handle"][0]["routes"]
check(server["routes"][0]["match"] == [{"host": [host]}], "one site, for PUBLIC_HOST")
handles = [r for r in routes if r.get("group")]
check(len(handles) == 3, "three routes: realtime, /api, the web app")
if len(handles) == 3:
    patterns = route_checks(check, [r.get("match") for r in handles])
    proxies = [[h for h in walk(r) if h.get("handler") == "reverse_proxy"] for r in handles]
    check([len(p) for p in proxies] == [1, 1, 0], "the realtime and /api routes proxy, the web app route does not")
    for name, group, h2c in zip(("realtime", "api"), proxies, (False, True)):
        if len(group) != 1:
            continue
        proxy = group[0]
        transport = proxy.get("transport", {})
        check([u["dial"] for u in proxy["upstreams"]] == ["127.0.0.1:8080"], name + ": upstream is the API on 127.0.0.1:8080")
        check(proxy.get("flush_interval") == -1, name + ": no response buffering")
        check(proxy.get("headers", {}).get("request", {}).get("set", {}).get("X-Forwarded-For") == ["{http.request.remote.host}"],
              name + ": X-Forwarded-For replaced by the peer address")
        check(transport.get("response_header_timeout") == 60 * 10**9, name + ": response header timeout 60 s")
        if h2c:
            check(transport.get("versions") == ["h2c"], name + ": h2c to the API")
        else:
            check("h2c" not in transport.get("versions", []), name + ": HTTP/1.1 to the API (an Upgrade cannot cross h2c)")
    web = handles[2]
    csp_sets = [h for h in walk(cfg) if h.get("handler") == "headers" and "Content-Security-Policy" in h.get("response", {}).get("set", {})]
    check(len(csp_sets) == 1 and csp_sets[0]["response"]["set"]["Content-Security-Policy"] == [csp], "one CSP, equal to csp.txt")
    check(len(csp_sets) == 1 and any(h is csp_sets[0] for h in walk(web)), "the CSP is on the web app route only")
    encodes = [h for h in walk(cfg) if h.get("handler") == "encode"]
    check(len(encodes) == 1 and set(encodes[0].get("encodings", {})) == {"zstd", "gzip"}, "one encode handler, zstd and gzip")
    check(len(encodes) == 1 and any(h is encodes[0] for h in walk(web)), "the encode handler is on the web app route")
    check(not [h for r in handles[:2] for h in walk(r) if h.get("handler") == "encode"], "no encode on the realtime or /api routes")
    roots = [h.get("root") for h in walk(web) if h.get("handler") == "vars" and "root" in h]
    check(len(roots) == 1 and roots[0] == "/srv/web/current", "the web app is served from /srv/web/current (the published release behind the mounted folder)")
    check(any(h.get("handler") == "file_server" for h in walk(web)), "the web app route is a file server")
sys.exit(1 if bad else 0)
' "$CSP" "$HOST" <<<"$1"
}

# The rig edge (Caddyfile.rig, AZ-4448): the release routing and hardening on plain HTTP behind nginx. No host, no TLS, no ACME;
# the client address is the one nginx resolved, believed only from the gateway of the `proxy` network.
check_rig_adapted() { # check_rig_adapted <adapted json>
  python3 -I -c "$ROUTING_PY"'
import json, sys

csp = sys.argv[1]
cfg = json.loads(sys.stdin.read())
bad = []

def check(ok, what):
    print(("PASS " if ok else "FAIL ") + "rig: " + what)
    if not ok:
        bad.append(what)

def walk(node):
    if isinstance(node, dict):
        yield node
        for value in node.values():
            yield from walk(value)
    elif isinstance(node, list):
        for value in node:
            yield from walk(value)

check(cfg.get("admin", {}).get("disabled") is True, "admin API off")
servers = cfg["apps"]["http"]["servers"]
check(len(servers) == 1, "one server (" + str(len(servers)) + ")")
server = next(iter(servers.values()))
check(server.get("listen") == [":8088"], "listens on :8088 only, plain HTTP (" + json.dumps(server.get("listen")) + ")")
check(server.get("protocols") == ["h1"], "client protocol h1 only (" + json.dumps(server.get("protocols")) + ")")
check(server.get("automatic_https", {}).get("disable") is True, "automatic HTTPS off (nginx terminates TLS)")
check("tls" not in cfg["apps"] and not server.get("tls_connection_policies"), "no TLS app, no certificate, no ACME")
check(server.get("trusted_proxies") == {"source": "static", "ranges": ["172.29.1.1/32"]},
      "X-Forwarded-For is believed only from the proxy network gateway 172.29.1.1/32 (" + json.dumps(server.get("trusted_proxies")) + ")")
check(server.get("trusted_proxies_strict") == 1, "trusted_proxies_strict: the rightmost untrusted address is the client ("
      + json.dumps({k: v for k, v in server.items() if k != "routes"}) + ")")

check(not [m for node in walk(server["routes"]) for m in (node.get("match") or []) if isinstance(m, dict) and "host" in m],
      "no host matcher: nginx picks the host")
body = [h for h in walk(server["routes"]) if h.get("handler") == "request_body"]
check(len(body) == 1 and body[0].get("max_size", 0) >= 64 * 2**30, "request body limit at least 64 GiB")

handles = [r for r in walk(server["routes"]) if r.get("group")]
check(len(handles) == 3, "three routes: realtime, /api, the web app (" + str(len(handles)) + ")")
if len(handles) == 3:
    route_checks(check, [r.get("match") for r in handles])
    proxies = [[h for h in walk(r) if h.get("handler") == "reverse_proxy"] for r in handles]
    check(all(len(p) == 1 for p in proxies), "each route has one reverse_proxy")
    if all(len(p) == 1 for p in proxies):
        for name, (proxy,), h2c in zip(("realtime", "api", "web app"), proxies, (False, True, True)):
            check([u["dial"] for u in proxy["upstreams"]] == ["api:8080"], name + ": upstream is the public listener api:8080")
            check(proxy.get("flush_interval") == -1, name + ": no response buffering")
            headers = proxy.get("headers", {}).get("request", {})
            xff = headers.get("set", {}).get("X-Forwarded-For")
            check(xff == ["{http.vars.client_ip}"] and "X-Forwarded-For" not in headers.get("add", {}),
                  name + ": X-Forwarded-For replaced by the client address Caddy resolved (" + json.dumps(xff) + ")")
            transport = proxy.get("transport", {})
            check(transport.get("response_header_timeout") == 60 * 10**9, name + ": response header timeout 60 s")
            if h2c:
                check(transport.get("versions") == ["h2c"], name + ": h2c to the API")
            else:
                check("h2c" not in transport.get("versions", []), name + ": HTTP/1.1 to the API (an Upgrade cannot cross h2c)")
    web = handles[2]
    csp_sets = [h for h in walk(cfg) if h.get("handler") == "headers" and "Content-Security-Policy" in h.get("response", {}).get("set", {})]
    check(len(csp_sets) == 1 and csp_sets[0]["response"]["set"]["Content-Security-Policy"] == [csp], "one CSP, equal to csp.txt")
    check(len(csp_sets) == 1 and csp_sets[0]["response"].get("deferred") is True, "the CSP replaces an upstream value (deferred set)")
    check(len(csp_sets) == 1 and any(h is csp_sets[0] for h in walk(web)), "the CSP is on the web app route only")
    encodes = [h for h in walk(cfg) if h.get("handler") == "encode"]
    check(len(encodes) == 1 and set(encodes[0].get("encodings", {})) == {"zstd", "gzip"}, "one encode handler, zstd and gzip")
    check(len(encodes) == 1 and any(h is encodes[0] for h in walk(web)), "the encode handler is on the web app route")
    check(not [h for r in handles[:2] for h in walk(r) if h.get("handler") == "encode"], "no encode on the realtime or /api routes")
fixed = ("Strict-Transport-Security", "X-Content-Type-Options", "Referrer-Policy", "Alt-Svc")
check(not [h for h in walk(cfg) if h.get("handler") == "headers" for f in fixed if f in json.dumps(h)],
      "HSTS, nosniff, Referrer-Policy stay the API\x27s; no Alt-Svc")
dials = [u["dial"] for h in walk(cfg) if h.get("handler") == "reverse_proxy" for u in h["upstreams"]]
check(not [d for d in dials if not d.endswith(":8080")], "no route to :8081, :9090 or :9091")
sys.exit(1 if bad else 0)
' "$CSP" <<<"$1"
}

for issuer in acme internal; do
  env=("PUBLIC_HOST=$HOST")
  if [[ "$issuer" == internal ]]; then env+=("TLS_ISSUER=internal"); fi
  if out="$(caddy "${env[@]}" -- validate 2>&1)"; then pass "caddy validate (issuer $issuer)"; else fail "caddy validate (issuer $issuer): $out"; fi
  if adapted="$(caddy "${env[@]}" -- adapt)"; then
    if check_adapted "$issuer" "$adapted"; then pass "adapted config (issuer $issuer)"; else fail "adapted config (issuer $issuer)"; fi
  else
    fail "caddy adapt (issuer $issuer)"
  fi
done

# The live MVP file: valid with its defaults (staging CA, no ACME email) and the adapted config as above.
if out="$(caddy_of "$MVP_CADDYFILE" "PUBLIC_HOST=$HOST" -- validate 2>&1)"; then pass "caddy validate (Caddyfile.mvp)"; else fail "caddy validate (Caddyfile.mvp): $out"; fi
if adapted="$(caddy_of "$MVP_CADDYFILE" "PUBLIC_HOST=$HOST" -- adapt)"; then
  if check_mvp_adapted "$adapted"; then pass "adapted config (Caddyfile.mvp)"; else fail "adapted config (Caddyfile.mvp)"; fi
else
  fail "caddy adapt (Caddyfile.mvp)"
fi

# The rig file: needs no environment (no host name, no ACME), so it validates and adapts bare.
if out="$(caddy_of "$RIG_CADDYFILE" -- validate 2>&1)"; then pass "caddy validate (Caddyfile.rig)"; else fail "caddy validate (Caddyfile.rig): $out"; fi
if adapted="$(caddy_of "$RIG_CADDYFILE" -- adapt)"; then
  if check_rig_adapted "$adapted"; then pass "adapted config (Caddyfile.rig)"; else fail "adapted config (Caddyfile.rig)"; fi
else
  fail "caddy adapt (Caddyfile.rig)"
fi

# Without PUBLIC_HOST the file must not load (no catch-all site).
if out="$(caddy -- adapt 2>&1)"; then fail "the file loads without PUBLIC_HOST"; else pass "refused without PUBLIC_HOST: ${out##*\"msg\":}"; fi
finish
