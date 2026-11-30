"""AZ-4023 on the stack: 11's doctor checks `public_url` and `proxy`, run as an operator runs them
(`docker compose exec api sunnycloud doctor`, e2e-ctl `exec-operator`), against the real public URL through a real proxy.

- AC-1: through the release Caddyfile both checks are Ok (`doctor` exiting 0 is AT-12-1 in suites/operator_cli).
- AC-2: `http://` public URL (plain http allowed in development), a name that does not resolve, a proxy that offers TLS
  1.2 at most, a proxy that offers HTTP/1.1 only: one Fail each, naming the fault.
- AC-3: an empty trusted-proxy list warns; a proxy that refuses bodies over 1 MB with 413 is a Fail naming 413.
- AC-4: three runs change no row and leave no upload session or blob behind.
- AC-5: no session, device, setup or worker token (nor the master key) in `doctor` or `doctor --json` output.

The api settings variants are `tests/api-variants/doctor-*.yml`. The three proxy faults are served by the second Caddy
of tests/compose.doctor.yml (service `doctor-proxy`, one port per fault, certificates from the stack's Caddy CA).
"""
import json

import pytest

from stackkit import Browser, device_token, operator_token

EXIT_FAIL = 2
CHECKS = ("public_url", "proxy")


def doctor(ctl, *flags):
    return ctl.call("exec-operator", args=["doctor", *flags])


def http_findings(result):
    """The `public_url` and `proxy` findings of a `doctor --json` run, `{check, level, message, remedy}` each."""
    envelope = json.loads(result["stdout"])
    return [f for f in envelope["data"]["findings"] if f["check"] in CHECKS]


def of(found, check):
    return [f for f in found if f["check"] == check]


def test_ac_1_through_the_release_caddyfile_the_public_url_and_proxy_findings_are_ok(fresh_install):
    # Act
    found = http_findings(doctor(fresh_install, "--json"))

    # Assert
    assert [f["level"] for f in of(found, "public_url")] == ["ok"], found
    assert [f["level"] for f in of(found, "proxy")] == ["ok", "ok"], found
    assert "TLS 1.3 and HTTP/2" in of(found, "public_url")[0]["message"], found
    assert "answered 401" in of(found, "proxy")[1]["message"], found


@pytest.mark.parametrize("variant, names", [
    ("doctor-plain-http", "not https"),
    ("doctor-unresolvable", "name resolution"),
    ("doctor-proxy-tls12", "TLS 1.2, not TLS 1.3"),
    ("doctor-proxy-http1", "HTTP/2"),
])
def test_ac_2_each_public_url_fault_is_one_fail_naming_it_with_a_remedy(api_variant, variant, names):
    # Arrange
    ctl = api_variant(variant)

    # Act
    result = doctor(ctl, "--json")

    # Assert
    url = of(http_findings(result), "public_url")
    assert result["exit_code"] == EXIT_FAIL, result
    assert [f["level"] for f in url] == ["fail"], url
    assert names in url[0]["message"], url
    assert url[0]["remedy"], url


def test_ac_3_an_empty_trusted_proxy_list_warns_that_all_clients_share_one_address(api_variant):
    # Arrange
    ctl = api_variant("doctor-no-trusted-proxies")

    # Act
    proxy = of(http_findings(doctor(ctl, "--json")), "proxy")

    # Assert
    assert proxy[0]["level"] == "warn", proxy
    assert "all clients share one address" in proxy[0]["message"], proxy
    assert proxy[1]["level"] == "ok", proxy


def test_ac_3_a_proxy_with_a_1_mb_body_limit_is_a_fail_naming_413_and_the_body_limit(api_variant):
    # Arrange
    ctl = api_variant("doctor-proxy-small-body")

    # Act
    result = doctor(ctl, "--json")

    # Assert
    found = http_findings(result)
    assert [f["level"] for f in of(found, "public_url")] == ["ok"], found
    probe = of(found, "proxy")[1]
    assert (result["exit_code"], probe["level"]) == (EXIT_FAIL, "fail"), found
    assert "413" in probe["message"] and "body limit" in probe["remedy"], probe


def test_ac_4_three_doctor_runs_change_no_row_and_leave_no_upload_behind(fresh_install):
    # Arrange
    ctl = fresh_install
    before = (ctl.call("db-probe", query="table_rows"), ctl.call("db-probe", query="audit_events"))

    # Act
    runs = [doctor(ctl, "--json") for _ in range(3)]
    after = (ctl.call("db-probe", query="table_rows"), ctl.call("db-probe", query="audit_events"))

    # Assert
    for result in runs:
        assert "answered 401" in of(http_findings(result), "proxy")[1]["message"], result
    assert after == before
    rows = after[0]
    assert (rows["upload_sessions"], rows["blobs"]) == (0, 0), rows


def test_ac_5_no_known_token_appears_in_doctor_or_doctor_json(fresh_install):
    # Arrange
    ctl = fresh_install
    setup = operator_token(ctl, "admin", "setup-token")
    browser = Browser()
    browser.sign_in("alice", setup_token=setup)
    session = [cookie.value for cookie in browser.jar if len(cookie.value) >= 16]
    tokens = [setup, *session, device_token(browser)]

    # Act
    runs = [doctor(ctl), doctor(ctl, "--json")]
    outputs = "\n".join(r["stdout"] + "\n" + r["stderr"] for r in runs)
    scan = ctl.call("inspect", secret_scan={"tokens": tokens, "outputs": outputs})["counts"]

    # Assert
    assert session, "the browser holds a session cookie"
    assert all(r["stdout"] for r in runs), runs
    assert {label: n for label, n in scan["outputs"].items() if n} == {}
