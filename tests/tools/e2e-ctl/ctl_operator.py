"""The e2e-ctl actions of the operator CLI and quota suites (AZ-3815 PT-12-1, PT-12-2; AZ-3772 AT-07a-2), mixed into
`ctl_actions.Actions`: the api container's cgroup v2 counters read on the host, the api recreated with a variant of its
settings, and a drift written into an account's quota row for `doctor` to find."""
from pathlib import Path

from ctl_errors import ActionError
from ctl_worker import PROC, _uuid

# `inspect {"usage": "api"}`: the api container's cgroup, found from its first process (`/proc/<pid>/cgroup`, the
# cgroup v2 line `0::<path>`), and the counters read under `/sys/fs/cgroup/<path>/`. They cover every process of the
# container (`docker-init`, `serve`, a `docker compose exec` command and the health checks), and a container start
# begins a new cgroup, so `memory.peak` counts from that start.
CGROUP = Path("/sys/fs/cgroup")
CGROUP_V2_PREFIX = "0::"
CGROUP_COUNTERS = ("memory.peak", "memory.current", "cpu.stat")
USEC = 1_000_000
# `api-variant` (environment.md, Api variant): the override files the api may be recreated with, each merged over the
# stack's compose files for that one `up`; `default` recreates it as the stack defines it.
API_VARIANTS_DIR = Path(__file__).resolve().parents[2] / "api-variants"
API_VARIANTS = frozenset({"default", "production-intervals", "github-oidc",
                          # AZ-4416, FT-P-79 step 3: a minimum client version above the web build, with its URL.
                          "version-gate"})
# The api's health check allows a 60 s start period (compose.test.yml).
API_VARIANT_HEALTHY_TIMEOUT_SECONDS = 120
# `quota-drift` (environment.md, Quota drift): the one write it makes, on the quota row of one account. The id is parsed
# as a UUID before it reaches the statement; no free-form SQL.
QUOTA_DRIFT_BYTES = 777
QUOTA_DRIFT_EDIT = ("UPDATE quota SET used_bytes = used_bytes + " + str(QUOTA_DRIFT_BYTES) +
                    " WHERE account_id = '{account}' RETURNING account_id")

# `vault-swap` (environment.md, Vault swap): what a server that lies about two files of a vault would do. Each file gets
# the ciphertext of the other and keeps its own wrapped key (`client_meta`). The ids are parsed as UUIDs before they
# reach the statement; no free-form SQL.
VAULT_SWAP = ("WITH pair AS (SELECT n.id AS node, r.id AS revision, r.client_meta AS meta FROM nodes n "
              "JOIN revisions r ON r.id = n.current_revision_id WHERE n.id IN ('{first}', '{second}')), "
              "moved AS (UPDATE revisions r SET node_id = other.node, client_meta = other.meta FROM pair mine, pair other "
              "WHERE r.id = mine.revision AND other.node <> mine.node), "
              "pointed AS (UPDATE nodes n SET current_revision_id = other.revision FROM pair other "
              "WHERE n.id IN ('{first}', '{second}') AND other.node <> n.id RETURNING n.id) SELECT count(*) FROM pointed")


class OperatorSuiteActions:
    """Uses `_checked`, `_compose`, `_container` and `_wait_healthy` of the class it is mixed into."""

    def api_usage(self):
        """The api container's `memory_peak_bytes` (`memory.peak`: the most its processes held since the container
        started, page cache included), `memory_bytes` now (`memory.current`) and `cpu_seconds` so far (`cpu.stat`
        `usage_usec`); a case reads it before and after a run."""
        pid = int(self._checked(["docker", "inspect", "-f", "{{.State.Pid}}", self._container("api")]).strip() or 0)
        if not pid:
            raise ActionError(409, "service_not_running", "service api has no process")
        try:
            lines = (PROC / str(pid) / "cgroup").read_text(encoding="utf-8").splitlines()
        except FileNotFoundError as error:
            raise ActionError(409, "service_not_running", "the api's first process ended while it was read") from error
        paths = [line[len(CGROUP_V2_PREFIX):] for line in lines if line.startswith(CGROUP_V2_PREFIX)]
        if len(paths) != 1:
            raise ActionError(500, "usage_failed", f"process {pid} of api has no cgroup v2 line (`0::`); "
                                                   "e2e-ctl reads cgroup v2 only")
        folder = CGROUP / paths[0].lstrip("/")
        try:
            counters = {name: (folder / name).read_text(encoding="utf-8") for name in CGROUP_COUNTERS}
        except FileNotFoundError as error:
            if not folder.is_dir():
                raise ActionError(409, "service_not_running", "the api's cgroup ended while it was read") from error
            raise ActionError(500, "usage_failed", f"{error.filename} is missing (memory.peak needs the memory "
                                                   "controller on cgroup v2 and Linux 5.19 or later)") from error
        stat = dict(line.split(None, 1) for line in counters["cpu.stat"].splitlines() if line.strip())
        values = (counters["memory.peak"].strip(), counters["memory.current"].strip(), stat.get("usage_usec", "").strip())
        if not all(value.isdigit() for value in values):
            raise ActionError(500, "usage_failed", f"unexpected cgroup counters of api: {values}")
        peak, current, usage_usec = (int(value) for value in values)
        return {"pid": pid, "memory_peak_bytes": peak, "memory_bytes": current, "cpu_seconds": usage_usec / USEC}

    def api_variant(self, params):
        """`{"variant"}`: the api recreated from the stack's compose files plus `tests/api-variants/<variant>.yml` (none
        for `default`), then healthy. A later `process-kill` restart keeps the variant, so the case that set one sets
        `default` again."""
        variant = params.get("variant")
        if not isinstance(variant, str) or variant not in API_VARIANTS:
            raise ActionError(400, "bad_request", f"variant is one of {sorted(API_VARIANTS)}")
        extra = () if variant == "default" else (str(API_VARIANTS_DIR / f"{variant}.yml"),)
        self._checked(self._compose("up", "-d", "--no-deps", "--no-build", "--force-recreate", "api", extra_files=extra))
        self._wait_healthy("api", API_VARIANT_HEALTHY_TIMEOUT_SECONDS)
        return {"variant": variant}

    def quota_drift(self, params):
        """`{"account"}`: `QUOTA_DRIFT_BYTES` added to the account's stored `used_bytes`, so it no longer matches what
        its revisions add up to; `edited` is 0 when the account has no quota row."""
        account = _uuid(params.get("account"), "account")
        out = self._checked(self._compose("exec", "-T", "db", "psql", "-U", "postgres", "-d", "sunnycloud", "-At",
                                          "-c", QUOTA_DRIFT_EDIT.format(account=account)))
        return {"account": account, "edited": sum(1 for line in out.splitlines() if line.strip() == account)}

    def vault_swap(self, params):
        """`{"first", "second"}` (the ids of two files of a vault): their ciphertexts change places; `swapped` is 2, or 0
        when one of them does not exist."""
        pair = {key: _uuid(params.get(key), key) for key in ("first", "second")}
        out = self._checked(self._compose("exec", "-T", "db", "psql", "-U", "postgres", "-d", "sunnycloud", "-At",
                                          "-c", VAULT_SWAP.format(**pair)))
        return {"swapped": int(out.strip())}
