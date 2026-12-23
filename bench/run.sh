#!/usr/bin/env bash
# MEASURING ONLY (AZ-4785 / AZ-4786), on a throwaway GitHub runner: server on the host, daemon in a network
# namespace behind 10 ms of delay each way and 1 Gbit/s.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT=$PWD BIN=$PWD/src/target/release S=/bench/secrets H=sunny.bench.test
RUNS=${RUNS:-3}
sudo mkdir -p /bench && sudo chown "$(id -u)" /bench && mkdir -p $S /bench/blobs /bench/repair /bench/caddy /bench/c
lsblk -d -o NAME,MODEL,ROTA,SIZE; findmnt -no SOURCE,FSTYPE,OPTIONS -T /bench; nproc; uname -r
python3 bench/disk.py
sudo modprobe sch_netem || { sudo apt-get update -qq; sudo apt-get install -y -qq "linux-modules-extra-$(uname -r)" >/dev/null; sudo modprobe sch_netem; }
sudo ip netns add cli
sudo ip link add v0 type veth peer name v1 netns cli
sudo ip addr add 10.231.1.1/24 dev v0; sudo ip link set v0 up
sudo ip -n cli addr add 10.231.1.2/24 dev v1; sudo ip -n cli link set v1 up; sudo ip -n cli link set lo up
sudo tc qdisc replace dev v0 root netem delay 10ms rate 1gbit limit 20000
sudo ip netns exec cli tc qdisc replace dev v1 root netem delay 10ms rate 1gbit limit 20000
echo "10.231.1.1 $H" | sudo tee -a /etc/hosts >/dev/null
hex() { openssl rand -hex "$1"; }
hex 24 > $S/pg; hex 24 > $S/worker; hex 32 > $S/share; hex 24 > $S/oidc; openssl rand 32 > $S/master_key; printf %s $S/master_key > $S/master_key_file
printf 'postgres://sunnycloud_migrator:%s@127.0.0.1:5432/sunnycloud' "$(hex 24)" > $S/db_migrator_url
printf 'postgres://sunnycloud:%s@127.0.0.1:5432/sunnycloud' "$(hex 24)" > $S/db_api_url
chmod 644 $S/*; chmod 600 $S/master_key
docker run -d --name db -p 127.0.0.1:5432:5432 --shm-size 256m -e POSTGRES_DB=sunnycloud -e POSTGRES_PASSWORD_FILE=/s/pg -e SUNNYCLOUD_SECRETS_DIR=/s \
  -v $S:/s:ro -v "$ROOT/deploy/postgres/initdb.d:/docker-entrypoint-initdb.d:ro" \
  postgres:18-trixie@sha256:bd5dfa494a5a259704365813dbfa5fa6b3e69be7348d43b547f540c730478583 postgres -c shared_buffers=256MB -c max_connections=200 >/dev/null
sudo ss -ltnp '( sport = :443 or sport = :80 )'
docker run -d --name caddy --network host -v "$ROOT/bench/Caddyfile:/etc/caddy/Caddyfile:ro" -v /bench/caddy:/data caddy:2 >/dev/null
(cd tests/mocks/idp && MOCK_IDP_PORT=9000 MOCK_IDP_BIND_HOST=0.0.0.0 MOCK_IDP_ISSUER=http://10.231.1.1:9000 MOCK_IDP_CLIENT_ID=bench \
  MOCK_IDP_CLIENT_SECRET_FILE=$S/oidc MOCK_IDP_REDIRECT_URIS=https://$H/api/v1/auth/providers/oidc/callback nohup bun src/main.ts >/bench/idp.log 2>&1 </dev/null &)
for _ in $(seq 60); do docker exec db pg_isready -q -h 127.0.0.1 -U postgres -d sunnycloud && break; sleep 1; done
export SUNNYCLOUD_ENVIRONMENT=development SUNNYCLOUD_ALLOW_PLAIN_HTTP_DEV=true SUNNYCLOUD_PUBLIC_URL=https://$H \
  SUNNYCLOUD_PUBLIC_ADDR=127.0.0.1:8080 SUNNYCLOUD_INTERNAL_ADDR=127.0.0.1:8081 SUNNYCLOUD_OPS_ADDR=127.0.0.1:9091 \
  SUNNYCLOUD_TRUSTED_PROXIES=127.0.0.1/32 SUNNYCLOUD_OIDC_ISSUER=http://10.231.1.1:9000 SUNNYCLOUD_OIDC_CLIENT_ID=bench \
  SUNNYCLOUD_BLOB_ROOT=/bench/blobs SUNNYCLOUD_DATA_SERVER_REPAIR_ROOT=/bench/repair SUNNYCLOUD_BLOB_FREE_RESERVE=1GiB SUNNYCLOUD_DEFAULT_QUOTA=100GiB \
  SUNNYCLOUD_DB_API_URL_FILE=$S/db_api_url SUNNYCLOUD_DB_MIGRATOR_URL_FILE=$S/db_migrator_url SUNNYCLOUD_MASTER_KEY_FILE_FILE=$S/master_key_file \
  SUNNYCLOUD_WORKER_API_TOKEN_FILE=$S/worker SUNNYCLOUD_SHARE_GRANT_KEY_FILE=$S/share SUNNYCLOUD_PROVIDER_OIDC_CLIENT_SECRET_FILE=$S/oidc
$BIN/sunnycloud migrate
$BIN/sunnycloud admin keycheck-init
nohup $BIN/sunnycloud serve >/bench/api.log 2>&1 </dev/null &
for _ in $(seq 60); do curl -skf -o /dev/null https://$H/api/v1/server-info && break; sleep 1; done
curl -skf -o /dev/null https://$H/api/v1/server-info || { tail -40 /bench/api.log; docker logs caddy 2>&1 | tail; exit 1; }
sudo cat /bench/caddy/caddy/pki/authorities/local/root.crt /etc/ssl/certs/ca-certificates.crt > /bench/ca.pem
TOKEN=$($BIN/sunnycloud --json admin setup-token | jq -r .data.token); echo "::add-mask::$TOKEN"
cli() { sudo ip netns exec cli sudo -u "$(id -un)" env SSL_CERT_FILE=/bench/ca.pem "$@"; }
sed -i "s#/data/cookies#/bench/cookies#; s#/data/src#/bench/src#g" bench/agent.py
ping_out=$(sudo ip netns exec cli ping -c5 -i .2 -q $H | tail -1); echo "$ping_out"
cli python3 bench/agent.py signin "$TOKEN"
daemon() { mkdir -p "$1/run"; chmod 700 "$1/run"; (cli env -u DBUS_SESSION_BUS_ADDRESS HOME="$1" XDG_RUNTIME_DIR="$1/run" "${2:-$BIN/sunnycloud-daemon}" >"$1/out" 2>&1 </dev/null &); cli python3 bench/agent.py login "$1"; }
revs() { docker exec db psql -U postgres -d sunnycloud -Atc 'select count(*) from revisions'; }
python3 - <<'P'
import os, random
r=random.Random(42)
for name,n in (('n200',200),('n2000',2000)):
    for i in range(n):
        d=f'/bench/src/{name}/d{i%(n//20):02d}'; os.makedirs(d,exist_ok=True)
        open(f'{d}/f{i:05d}.bin','wb').write(os.urandom(int(1024*1024**r.random())))
os.makedirs('/bench/src/big'); f=open('/bench/src/big/big.bin','wb')
for _ in range(1024): f.write(os.urandom(1<<20))
os.makedirs('/bench/src/mid')
for i in range(40): open(f'/bench/src/mid/m{i:02d}.bin','wb').write(os.urandom(20<<20))
P
daemon /bench/c/up
want=0
for x in ${UPLOADS:-n200 n2000 big mid}; do
  read -r n size < <(python3 bench/agent.py scan /bench/src/$x); want=$((want+n)); echo "set $x: $n files, $size bytes"
  cli python3 bench/agent.py pair /bench/c/up /bench/src/$x /$x
  for _ in $(seq 1200); do [ "$(revs)" -ge $want ] && break; sleep .5; done; [ "$(revs)" -ge $want ]
done
sudo pkill -x sunnycloud-daem || true; sleep 2; sync
one() { # SET RUN BINARY LABEL
  local h=/bench/c/$4-$1-$2 d=/bench/c/$4-$1-$2/files n size t0 t1
  mkdir -p $d; daemon $h "$3"; sleep 2; read -r n size < <(python3 bench/agent.py scan /bench/src/$1)
  sync; t0=$(date +%s.%N); cli python3 bench/agent.py pair $h $d /$1 >/dev/null
  python3 bench/agent.py wait $d $n $size 900 >/dev/null || { echo "TIMEOUT $1"; tail -20 $h/out; tail -5 $h/.local/state/sunnycloud/daemon.log; return 1; }
  t1=$(date +%s.%N); sleep 1
  [ "$(python3 bench/agent.py digest $d)" = "$(python3 bench/agent.py digest /bench/src/$1)" ] || { echo "CONTENT DIFFERS"; return 1; }
  local rss; rss=$(awk '/VmHWM/{print $2}' "/proc/$(pgrep -nx sunnycloud-daem)/status")
  python3 - "$4" "$1" "$2" "$t0" "$t1" "${rss:-0}" "$h/out" <<'P'
import sys
label,st,run,t0,t1,rss,out=sys.argv[1:]; t0=float(t0); total=float(t1)-t0
print(f"RESULT {label} {st} run {run}: {total:.2f} s, hashes ok, peak rss {int(rss)//1024} MiB")
for l in open(out):
    p=l.split()
    if p[:2]==['BENCH','mark'] and float(p[2])>t0: print(f"  +{float(p[2])-t0:7.3f} {' '.join(p[3:])}")
    elif p[:3]==['BENCH','sum','downloads']: print(f"    {p[3]:26} n={p[4]:>5} sum={float(p[5]):8.3f} mean_ms={1e3*float(p[5])/int(p[4]):7.2f} max_ms={1e3*float(p[6]):7.1f}")
P
  sudo pkill -x sunnycloud-daem || true; sleep 1; rm -rf $h
}
for r in $(seq "$RUNS"); do
  cli python3 bench/agent.py signin ""; [ "$r" = 1 ] && SETS="n2000 big mid" || SETS=n2000
  for b in "$@"; do for x in ${SETS:-n200 n2000 big}; do one $x $r "${b#*=}" "${b%%=*}"; done; done
done
if [ -n "${SMOKE:-}" ]; then cli python3 bench/agent.py signin ""; cli python3 bench/smoke.py "$SMOKE"; fi
