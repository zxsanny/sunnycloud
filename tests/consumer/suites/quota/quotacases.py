"""What the quota acceptance cases (AZ-3772) share: alice on a fresh install with her account id, her own quota as the
public API shows it, her limit set through the operator CLI, `doctor --json` findings, the blob volume's free space and
floor as `doctor --pre-flight` reports them, and the limits the api runs with (e2e-ctl `inspect {"settings": "api"}`)."""
import json
import re

from jobkit import Media

QUOTA = "/api/v1/accounts/me/quota"
# doctor's exit codes: 0 all ok, 1 a warn, 2 a fail (src/server/src/doctor_command.rs).
DOCTOR_EXITS = (0, 1, 2)
# The `blob_volume` finding of doctor (04 doctor/volume.rs): "free space N bytes is at or above the floor of M bytes",
# or "... is under the floor of M bytes".
BLOB_SPACE = re.compile(r"free space (\d+) bytes is (?:at or above|under) the floor of (\d+) bytes")


class Alice:
    """alice signed in on a fresh install (the first admin), her files (`jobkit.Media`) and her account id."""

    def __init__(self, ctl):
        self.media = Media(ctl)
        status, me = self.media.browser.api("/api/v1/accounts/me")
        assert status == 200, me
        self.id = me["id"]

    def quota(self):
        """`{"limit_bytes", "effective_limit", "used", "reserved"}` of her own account."""
        status, body = self.media.browser.api(QUOTA)
        assert status == 200, body
        return body


def set_quota(ctl, account_id, size):
    """`sunnycloud admin user set-quota <account> <size>` in the api container; the size as the CLI takes it (`200GiB`)."""
    result = ctl.call("exec-operator", args=["admin", "user", "set-quota", account_id, size])
    assert result["exit_code"] == 0, result
    return result


def doctor_findings(ctl, *flags):
    """The exit code and `{check, level, message, remedy}` of every finding of `doctor --json` (with `flags`, e.g.
    `--pre-flight`). A `warn` anywhere exits 1 and a `fail` 2, whichever check it comes from (the media worker fails
    for up to one status interval after a restore), so the caller judges the findings it is about."""
    result = ctl.call("exec-operator", args=["doctor", *flags, "--json"])
    assert result["exit_code"] in DOCTOR_EXITS, result
    return result["exit_code"], json.loads(result["stdout"])["data"]["findings"]


def blob_volume_space(ctl):
    """`(free bytes, floor bytes)` of the blob volume, from the `blob_volume` finding of `doctor --pre-flight`."""
    _, findings = doctor_findings(ctl, "--pre-flight")
    spaces = [BLOB_SPACE.search(f["message"]) for f in findings if f["check"] == "blob_volume"]
    found = [match for match in spaces if match]
    assert len(found) == 1, f"no free-space line in the blob_volume findings: {findings}"
    return int(found[0][1]), int(found[0][2])


def api_setting(ctl, name, product_default):
    """The value of a `SUNNYCLOUD_*` setting the api container was created with, or the product's own default when the
    stack leaves it unset. The binary refuses to start on a value it cannot bind, so a running api uses it."""
    settings = ctl.call("inspect", settings="api")["settings"]
    assert name in settings, f"e2e-ctl `inspect settings` does not report {name}: {sorted(settings)}"
    value = settings[name]
    return product_default if value is None else value
