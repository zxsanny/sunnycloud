"""The e2e-ctl security inspections, mixed into `ctl_actions.Actions`: the secret scan (counts of secrets in every log,
audit row, process list and what the consumer was shown) and the api role's DDL check."""
import base64
import json

from ctl_errors import ActionError
from ctl_worker import PAIR_DECODERS

MASTER_KEY_SECRET = "master_key"
API_URL_SECRET = "db_api_url"
TOKEN_MIN_LENGTH = 16
# The services whose logs `secret-scan` reads: the SUT and its dependencies, not the consumer (its pytest output is the
# test's own, not the product's). The second supervisor pair is read only where the stack defines it (compose.h2.yml):
# `compose logs` refuses a service name the stack does not have.
LOG_SERVICES = ("api", "worker", "decoder-interactive", "decoder-general", "caddy", "db", "mock-idp", "migrate", "keycheck")
PAIR_LOG_SERVICES = ("worker-b", *PAIR_DECODERS)
# The DDL the api role must not run; inside a transaction that is rolled back, so an allowed statement changes nothing.
ROLE_STATEMENTS = {
    "drop_table": "BEGIN; DROP TABLE audit_log; ROLLBACK;",
    "create_table": "BEGIN; CREATE TABLE e2e_role_probe (x int); ROLLBACK;",
}


class SecurityActions:
    """Uses `_checked`, `_compose`, `_run`, `_container`, `secrets_dir` and `worker_token_needles` of the class it is
    mixed into."""

    def _secret(self, name):
        return (self.secrets_dir / name).read_text(encoding="utf-8").strip()

    def secret_scan(self, params):
        """How often each given token (and the master key, as hex, base64 and raw text, and the worker tokens of the run,
        `worker_token_needles`) occurs in the logs of every container of the stack, in the text of every audit row, in
        the host's `ps` output and in `outputs` (the text the consumer was shown, so a secret the consumer never holds
        is looked for there too). Only counts come back: a needle is never echoed, and the ctl audit line holds no body."""
        tokens = params.get("tokens") if isinstance(params, dict) else None
        if not isinstance(tokens, list) or not all(isinstance(t, str) and len(t) >= TOKEN_MIN_LENGTH for t in tokens):
            raise ActionError(400, "bad_request", f"tokens is a list of texts of at least {TOKEN_MIN_LENGTH} characters")
        key = (self.secrets_dir / MASTER_KEY_SECRET).read_bytes()
        needles = {f"token_{i}": t for i, t in enumerate(tokens)}
        needles.update({"master_key_hex": key.hex(), "master_key_base64": base64.b64encode(key).decode(),
                        "master_key_base64url": base64.urlsafe_b64encode(key).decode().rstrip("=")})
        needles.update(self.worker_token_needles())
        outputs = params.get("outputs", "")
        if not isinstance(outputs, str):
            raise ActionError(400, "bad_request", "outputs is the text of what the consumer was shown")
        defined = self._checked(self._compose("config", "--services")).split()
        services = [*LOG_SERVICES, *(name for name in PAIR_LOG_SERVICES if name in defined)]
        places = {
            "outputs": outputs,
            "logs": self._checked(self._compose("logs", "--no-color", "--no-log-prefix", *services)),
            "audit": self._checked(self._compose("exec", "-T", "db", "psql", "-U", "postgres", "-d", "sunnycloud", "-At",
                                                 "-c", "SELECT row_to_json(a)::text FROM audit_log a")),
            "ps": self._checked(["ps", "-eo", "args"]),
        }
        raw_key = key.decode("latin-1")
        counts = {place: {label: text.count(needle) for label, needle in needles.items()} for place, text in places.items()}
        for place, text in places.items():
            counts[place]["master_key_raw"] = text.count(raw_key)
        return {"counts": counts}

    def db_role_check(self):
        """Runs each statement of `ROLE_STATEMENTS` with the api's own connection string (handed to psql on stdin, never
        on a command line) and reports `denied` with the SQLSTATE, or `allowed`; then the names of the api container's
        environment variables and mounted secrets that mention the migrator."""
        url = self._secret(API_URL_SECRET)
        results = {}
        for label, statement in ROLE_STATEMENTS.items():
            script = 'read -r url; exec psql "$url" -v ON_ERROR_STOP=1 -v VERBOSITY=verbose -At -c "$1"'
            code, _, err = self._run(self._compose("exec", "-T", "db", "sh", "-c", script, "sh", statement), input=url + "\n")
            if code == 0:
                results[label] = {"result": "allowed"}
                continue
            words = err.replace(":", " ").split()
            sqlstate = next((w for w in words if len(w) == 5 and w.isalnum() and w[:2].isdigit()), "")
            results[label] = {"result": "denied", "sqlstate": sqlstate}
        container = self._container("api")
        env_names = [entry.split("=", 1)[0] for entry in
                     json.loads(self._checked(["docker", "inspect", "-f", "{{json .Config.Env}}", container]) or "[]")]
        mounts = json.loads(self._checked(["docker", "inspect", "-f", "{{json .Mounts}}", container]) or "[]")
        secret_names = sorted(m["Destination"].rsplit("/", 1)[1] for m in mounts if m.get("Destination", "").startswith("/run/secrets/"))
        migrator = [n for n in env_names + secret_names if "MIGRATOR" in n.upper()]
        return {"statements": results, "api_secrets": secret_names, "migrator_names": migrator}
