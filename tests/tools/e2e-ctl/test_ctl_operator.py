"""Unit tests of the e2e-ctl additions of the operator CLI and quota suites (AZ-3815 PT-12-1, PT-12-2; AZ-3772): the
timed `exec-operator` answer, `inspect {"usage": "api"}` (cgroup v2 counters in a fake /proc and /sys/fs/cgroup),
`inspect {"settings": "api"}`, `api-variant` and `quota-drift`. Fake docker, no docker needed."""
import json
import re
import sys
import tempfile
import unittest
from pathlib import Path

import ctl_actions
import ctl_operator

API_PID = 6100
SCOPE = "system.slice/docker-0123abcd.scope"
CGROUP_LINE = f"0::/{SCOPE}\n"
CPU_STAT = "usage_usec 2500000\nuser_usec 2000000\nsystem_usec 500000\nnr_periods 0\n"
ACCOUNT = "0193b2a4-5c6d-4e7f-8a9b-0c1d2e3f4a5b"
STACK_COMPOSE = Path(__file__).resolve().parents[2] / "compose.test.yml"
INTERVAL_KEY = re.compile(r"^\s+(SUNNYCLOUD_\w+_INTERVAL):", re.MULTILINE)
WEB_PACKAGE = Path(__file__).resolve().parents[3] / "src" / "web" / "package.json"
VARIANT_SETTING = re.compile(r"^\s+SUNNYCLOUD_(MIN_CLIENT_VERSION|UPDATE_URL):\s*(\S+)\s*$", re.MULTILINE)
# A /proc/net/tcp block with one listener on :8080, then the block end the sampler prints.
TCP_BLOCK = ("  sl  local_address rem_address   st tx_queue rx_queue\n"
             "   0: 00000000:1F90 00000000:0000 0A 00000000:00000000\n---\n")


class FakeDocker:
    def __init__(self, psql=ACCOUNT + "\nUPDATE 1\n"):
        self.calls = []
        self.pid = API_PID
        self.psql = psql
        self.env = ["PATH=/usr/bin", "SUNNYCLOUD_MAX_OPEN_SESSIONS=4", "SUNNYCLOUD_MASTER_KEY_FILE=/run/secrets/k"]

    def __call__(self, args):
        self.calls.append(args)
        if "psql" in args:
            return 0, self.psql, ""
        if "ps" in args:
            return 0, "container-1\n", ""
        if "{{.State.Pid}}" in args:
            return 0, f"{self.pid}\n", ""
        if "{{json .Config.Env}}" in args:
            return 0, json.dumps(self.env) + "\n", ""
        if "inspect" in args:
            return 0, "healthy\n", ""
        return 0, "", ""


class OperatorActionsTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.proc, self.cgroup = root / "proc", root / "cgroup"
        self.saved = ctl_operator.PROC, ctl_operator.CGROUP
        ctl_operator.PROC, ctl_operator.CGROUP = self.proc, self.cgroup
        self.docker = FakeDocker()
        self.actions = ctl_actions.Actions("proj", ["/x/compose.test.yml", "/x/compose.h2.yml"], self.tmp.name,
                                           run=self.docker, sleep=lambda _: None)

    def tearDown(self):
        ctl_operator.PROC, ctl_operator.CGROUP = self.saved
        self.tmp.cleanup()

    def api_process(self, cgroup_line=CGROUP_LINE, counters=None):
        (self.proc / str(API_PID)).mkdir(parents=True)
        (self.proc / str(API_PID) / "cgroup").write_text(cgroup_line, encoding="utf-8")
        folder = self.cgroup / SCOPE
        folder.mkdir(parents=True)
        files = {"memory.peak": "734003200\n", "memory.current": "209715200\n", "cpu.stat": CPU_STAT}
        for name, text in (files if counters is None else counters).items():
            (folder / name).write_text(text, encoding="utf-8")

    def refused(self, call, params):
        with self.assertRaises(ctl_actions.ActionError) as raised:
            call(params)
        return raised.exception.status, raised.exception.code

    def test_exec_operator_times_the_command_and_counts_the_stdout_lines_before_the_cut(self):
        # Arrange
        out = "users:\n" + "".join(f"ds29-{n:03d}@example.test active\n" for n in range(500))
        ticks = iter([100.0, 101.2345])
        actions = ctl_actions.Actions("proj", "/x/compose.yml", self.tmp.name, run=lambda args: (0, out, ""),
                                      clock=lambda: next(ticks))

        # Act
        result = actions.exec_operator({"args": ["admin", "user", "list"]})

        # Assert
        self.assertGreater(len(out), ctl_actions.BODY_LIMIT)
        self.assertEqual((result["stdout_lines"], result["elapsed_ms"]), (501, 1234))
        self.assertEqual(result["stdout"], out[-ctl_actions.BODY_LIMIT:])

    def test_exec_operator_with_watch_listeners_also_times_the_command_and_counts_its_lines(self):
        # Arrange
        ticks = iter([7.0, 7.5])
        actions = ctl_actions.Actions("proj", "/x/compose.yml", self.tmp.name, run=lambda args: (0, "a\nb\n", ""),
                                      clock=lambda: next(ticks))
        loop = f"import sys, time\nfor _ in range(200):\n    sys.stdout.write({TCP_BLOCK!r}); sys.stdout.flush(); time.sleep(0.02)"
        actions._sampler_args = lambda: [sys.executable, "-c", loop]

        # Act
        result = actions.exec_operator({"args": ["doctor"], "watch_listeners": True})

        # Assert
        self.assertEqual(result, {"exit_code": 0, "stdout": "a\nb\n", "stderr": "", "stdout_lines": 2, "elapsed_ms": 500,
                                  "listening_before": [8080], "new_listening": []})

    def test_usage_api_reads_the_containers_cgroup_counters_on_the_host(self):
        # Arrange
        self.api_process()

        # Act
        usage = self.actions.inspect({"usage": "api"})

        # Assert
        self.assertEqual(usage, {"pid": API_PID, "memory_peak_bytes": 734003200, "memory_bytes": 209715200,
                                 "cpu_seconds": 2.5})
        self.assertEqual(self.docker.calls[-1], ["docker", "inspect", "-f", "{{.State.Pid}}", "container-1"])

    def test_usage_api_of_a_stopped_container_or_a_vanished_process_is_not_running(self):
        # Arrange: docker reports pid 0 for a stopped container; API_PID has no /proc entry.
        outcomes = []

        # Act
        for pid in (0, API_PID):
            self.docker.pid = pid
            outcomes.append(self.refused(self.actions.inspect, {"usage": "api"}))

        # Assert
        self.assertEqual(outcomes, [(409, "service_not_running")] * 2)

    def test_usage_api_whose_cgroup_is_gone_is_not_running(self):
        # Arrange
        (self.proc / str(API_PID)).mkdir(parents=True)
        (self.proc / str(API_PID) / "cgroup").write_text(CGROUP_LINE, encoding="utf-8")

        # Act
        outcome = self.refused(self.actions.inspect, {"usage": "api"})

        # Assert
        self.assertEqual(outcome, (409, "service_not_running"))

    def test_usage_api_without_memory_peak_in_a_live_cgroup_is_an_error_not_a_stopped_service(self):
        # Arrange
        self.api_process(counters={"memory.current": "1\n", "cpu.stat": CPU_STAT})

        # Act
        outcome = self.refused(self.actions.inspect, {"usage": "api"})

        # Assert
        self.assertEqual(outcome, (500, "usage_failed"))

    def test_usage_api_on_a_cgroup_v1_host_is_an_error(self):
        # Arrange
        self.api_process(cgroup_line="12:memory:/docker/0123abcd\n")

        # Act
        outcome = self.refused(self.actions.inspect, {"usage": "api"})

        # Assert
        self.assertEqual(outcome, (500, "usage_failed"))

    def test_usage_api_with_an_unreadable_counter_is_an_error(self):
        # Arrange
        self.api_process(counters={"memory.peak": "max\n", "memory.current": "1\n", "cpu.stat": "user_usec 1\n"})

        # Act
        outcome = self.refused(self.actions.inspect, {"usage": "api"})

        # Assert
        self.assertEqual(outcome, (500, "usage_failed"))

    def test_settings_api_reports_the_limit_settings_and_null_for_an_unset_one(self):
        # Act
        settings = self.actions.inspect({"settings": "api"})["settings"]

        # Assert
        self.assertEqual((settings["SUNNYCLOUD_MAX_OPEN_SESSIONS"], settings["SUNNYCLOUD_BLOB_PREALLOCATE"]), ("4", None))
        self.assertNotIn("SUNNYCLOUD_MASTER_KEY_FILE", settings)

    def test_api_variant_recreates_the_api_with_the_variant_file_after_the_stacks_files_until_healthy(self):
        # Act
        result = self.actions.api_variant({"variant": "production-intervals"})

        # Assert
        up = self.docker.calls[0]
        variant_file = str(ctl_operator.API_VARIANTS_DIR / "production-intervals.yml")
        self.assertEqual(up[4:10], ["-f", "/x/compose.test.yml", "-f", "/x/compose.h2.yml", "-f", variant_file])
        self.assertEqual(up[-6:], ["up", "-d", "--no-deps", "--no-build", "--force-recreate", "api"])
        self.assertIn("{{if .State.Health}}{{.State.Health.Status}}{{else}}none{{end}}", self.docker.calls[-1])
        self.assertEqual(result, {"variant": "production-intervals"})

    def test_api_variant_default_recreates_the_api_from_the_stacks_files_only(self):
        # Act
        self.actions.api_variant({"variant": "default"})

        # Assert
        up = self.docker.calls[0]
        self.assertEqual([arg for arg in up if arg.endswith(".yml")], ["/x/compose.test.yml", "/x/compose.h2.yml"])

    def test_api_variant_default_then_removes_the_doctor_fault_proxy(self):
        # Act
        self.actions.api_variant({"variant": "default"})

        # Assert
        removal = self.docker.calls[-1]
        self.assertEqual(removal[-4:], ["rm", "--stop", "--force", "doctor-proxy"])
        self.assertIn(str(ctl_operator.DOCTOR_PROXY_FILE), removal)

    def test_a_doctor_proxy_variant_starts_the_fault_proxy_healthy_before_the_api_with_both_files(self):
        # Act
        result = self.actions.api_variant({"variant": "doctor-proxy-small-body"})

        # Assert
        proxy, api = self.docker.calls[0], self.docker.calls[1]
        variant_file = str(ctl_operator.API_VARIANTS_DIR / "doctor-proxy-small-body.yml")
        files = ["-f", "/x/compose.test.yml", "-f", "/x/compose.h2.yml", "-f", str(ctl_operator.DOCTOR_PROXY_FILE),
                 "-f", variant_file]
        self.assertEqual((proxy[4:12], api[4:12]), (files, files))
        self.assertEqual(proxy[-3:], ["--wait-timeout", "60", "doctor-proxy"])
        self.assertIn("--wait", proxy)
        self.assertEqual(api[-6:], ["up", "-d", "--no-deps", "--no-build", "--force-recreate", "api"])
        self.assertNotIn("rm", [arg for call in self.docker.calls for arg in call])
        self.assertEqual(result, {"variant": "doctor-proxy-small-body"})

    def test_an_api_settings_variant_of_the_doctor_suite_does_not_start_the_fault_proxy(self):
        # Act
        self.actions.api_variant({"variant": "doctor-no-trusted-proxies"})

        # Assert
        self.assertNotIn("doctor-proxy", [arg for call in self.docker.calls for arg in call])

    def test_the_fault_proxy_compose_file_exists(self):
        # Assert
        self.assertTrue(ctl_operator.DOCTOR_PROXY_FILE.is_file())

    def test_api_variant_refuses_a_variant_it_does_not_list_before_any_command(self):
        # Act
        outcomes = [self.refused(self.actions.api_variant, params)
                    for params in ({}, {"variant": "../compose.test"}, {"variant": ["default"]})]

        # Assert
        self.assertEqual((outcomes, self.docker.calls), ([(400, "bad_request")] * 3, []))

    def test_every_listed_api_variant_but_default_has_its_override_file(self):
        # Act
        missing = [name for name in ctl_operator.API_VARIANTS - {"default"}
                   if not (ctl_operator.API_VARIANTS_DIR / f"{name}.yml").is_file()]

        # Assert
        self.assertEqual(missing, [])

    def test_production_intervals_sets_every_interval_the_stack_shortens(self):
        # Arrange
        shortened = set(INTERVAL_KEY.findall(STACK_COMPOSE.read_text(encoding="utf-8")))

        # Act
        variant = (ctl_operator.API_VARIANTS_DIR / "production-intervals.yml").read_text(encoding="utf-8")

        # Assert
        self.assertTrue(shortened)
        self.assertEqual(shortened - set(INTERVAL_KEY.findall(variant)), set())

    def test_version_gate_raises_the_minimum_above_the_web_build_and_sets_an_https_update_url(self):
        # Arrange
        web = json.loads(WEB_PACKAGE.read_text(encoding="utf-8"))["version"]

        # Act
        variant = (ctl_operator.API_VARIANTS_DIR / "version-gate.yml").read_text(encoding="utf-8")
        settings = dict(VARIANT_SETTING.findall(variant))

        # Assert
        self.assertEqual(set(settings), {"MIN_CLIENT_VERSION", "UPDATE_URL"})
        minimum = tuple(int(part) for part in settings["MIN_CLIENT_VERSION"].split("."))
        self.assertGreater(minimum, tuple(int(part) for part in web.split(".")))
        self.assertTrue(settings["UPDATE_URL"].startswith("https://"), settings)

    def test_quota_drift_runs_the_one_fixed_update_on_the_canonical_account_id(self):
        # Act
        result = self.actions.quota_drift({"account": ACCOUNT.upper()})

        # Assert
        statement = self.docker.calls[-1][-1]
        self.assertEqual(self.docker.calls[-1][-11:-1],
                         ["exec", "-T", "db", "psql", "-U", "postgres", "-d", "sunnycloud", "-At", "-c"])
        self.assertEqual(statement, ctl_operator.QUOTA_DRIFT_EDIT.format(account=ACCOUNT))
        self.assertIn("used_bytes = used_bytes + 777", statement)
        self.assertEqual(result, {"account": ACCOUNT, "edited": 1})

    def test_quota_drift_of_an_account_without_a_quota_row_edits_nothing(self):
        # Arrange
        self.docker.psql = "UPDATE 0\n"

        # Act
        result = self.actions.quota_drift({"account": ACCOUNT})

        # Assert
        self.assertEqual(result["edited"], 0)

    def test_quota_drift_refuses_an_id_that_is_not_a_uuid_before_any_command(self):
        # Act
        outcomes = [self.refused(self.actions.quota_drift, params)
                    for params in ({}, {"account": "x' OR '1'='1"}, {"account": 7})]

        # Assert
        self.assertEqual((outcomes, self.docker.calls), ([(400, "bad_request")] * 3, []))

    def test_the_new_actions_are_listed_and_served(self):
        # Act
        handlers = self.actions.handlers()

        # Assert
        listed = json.loads((Path(ctl_actions.__file__).with_name("actions.json")).read_text(encoding="utf-8"))["actions"]
        self.assertLessEqual({"api-variant", "quota-drift"}, set(listed) & set(handlers))


if __name__ == "__main__":
    unittest.main()
