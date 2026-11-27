"""Unit tests of e2e-ctl `inspect {"usage"}` (PT-09-1, PT-09-3): a supervisor's peak and current RSS and CPU time read
on the host's /proc. Fake docker and a fake /proc in a temporary folder."""
import os
import tempfile
import unittest
from pathlib import Path

import ctl_actions
import ctl_worker

INIT_PID, WORKER_PID = 5100, 5123
STATUS = "Name:\tsunnycloud-work\nVmHWM:\t   40960 kB\nVmRSS:\t   30720 kB\nThreads:\t9\n"
# Fields 14 and 15 (utime, stime) are 250 and 50 ticks; the command holds a space and a `)`.
STAT = f"{WORKER_PID} (sunny cloud)) S {INIT_PID} 1 1 0 -1 4194560 100 0 0 0 250 50 0 0 20 0 9 0 1234 0 0\n"


class UsageTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.proc = Path(self.tmp.name)
        self.calls = []
        self.state_pid = INIT_PID
        self.actions = ctl_actions.Actions("proj", ["/x/compose.test.yml", "/x/compose.h2.yml"], self.tmp.name,
                                           run=self.docker, sleep=lambda _: None)
        self.saved_proc, ctl_worker.PROC = ctl_worker.PROC, self.proc

    def tearDown(self):
        ctl_worker.PROC = self.saved_proc
        self.tmp.cleanup()

    def docker(self, args):
        self.calls.append(args)
        if "ps" in args:
            return 0, "container-1\n", ""
        if "{{.State.Pid}}" in args:
            return 0, f"{self.state_pid}\n", ""
        return 0, "", ""

    def process(self, pid, comm, children=(), status=STATUS, stat=STAT):
        folder = self.proc / str(pid)
        (folder / "task" / str(pid)).mkdir(parents=True)
        (folder / "comm").write_text(comm + "\n", encoding="utf-8")
        (folder / "task" / str(pid) / "children").write_text(" ".join(map(str, children)) + " ", encoding="utf-8")
        (folder / "status").write_text(status, encoding="utf-8")
        (folder / "stat").write_text(stat, encoding="utf-8")

    def test_usage_reads_the_supervisor_under_docker_init(self):
        # Arrange
        self.process(INIT_PID, "docker-init", children=[WORKER_PID])
        self.process(WORKER_PID, "sunnycloud-work")

        # Act
        usage = self.actions.inspect({"usage": "worker-b"})

        # Assert
        self.assertEqual(usage, {"pid": WORKER_PID, "peak_rss_bytes": 40960 * 1024, "rss_bytes": 30720 * 1024,
                                 "cpu_seconds": 300 / os.sysconf("SC_CLK_TCK")})

    def test_usage_reads_the_first_process_itself_when_it_is_not_docker_init(self):
        # Arrange
        self.state_pid = WORKER_PID
        self.process(WORKER_PID, "sunnycloud-work")

        # Act
        usage = self.actions.inspect({"usage": "worker"})

        # Assert
        self.assertEqual(usage["pid"], WORKER_PID)

    def test_usage_refuses_a_service_that_is_not_a_supervisor_before_any_docker_call(self):
        # Act
        with self.assertRaises(ctl_actions.ActionError) as raised:
            self.actions.inspect({"usage": "decoder-general"})

        # Assert
        self.assertEqual((raised.exception.status, self.calls), (400, []))

    def test_usage_of_a_stopped_or_vanished_supervisor_is_not_running(self):
        # Arrange
        self.state_pid = 0
        self.process(INIT_PID, "docker-init", children=[WORKER_PID])  # its child is gone from /proc

        # Act
        statuses = []
        for state_pid in (0, INIT_PID):
            self.state_pid = state_pid
            with self.assertRaises(ctl_actions.ActionError) as raised:
                self.actions.inspect({"usage": "worker"})
            statuses.append(raised.exception.status)

        # Assert
        self.assertEqual(statuses, [409, 409])

    def test_usage_of_a_docker_init_without_a_child_is_not_running(self):
        # Arrange
        self.process(INIT_PID, "docker-init", children=[])

        # Act
        with self.assertRaises(ctl_actions.ActionError) as raised:
            self.actions.inspect({"usage": "worker"})

        # Assert
        self.assertEqual(raised.exception.status, 409)

    def test_usage_with_more_than_one_child_of_docker_init_is_an_error(self):
        # Arrange
        self.process(INIT_PID, "docker-init", children=[WORKER_PID, WORKER_PID + 1])

        # Act
        with self.assertRaises(ctl_actions.ActionError) as raised:
            self.actions.inspect({"usage": "worker"})

        # Assert
        self.assertEqual(raised.exception.status, 500)


if __name__ == "__main__":
    unittest.main()
