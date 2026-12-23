"""The app signed in to the real server on the virtual phone. Each step runs in a new app process (`AppSteps` of the
instrumented tests), so what the next one finds is what was stored. The browser's part of the sign-in is played by the
consumer's `Browser`; `test_sign_in.py` does it in the phone's own browser."""
import subprocess

from android.phone import OUT, PACKAGE
from stackkit import Browser, Drive, operator_token

SERVER = "https://sunnycloud.test"


class Session:
    """The signed-in phone and every token it has had."""

    def __init__(self, phone, ctl):
        self.phone, self.ctl, self.secrets, self.web = phone, ctl, set(), None

    def install(self):
        """The debug app and its steps, with access to every photo."""
        for apk in ("app-debug.apk", "app-debug-androidTest.apk"):
            self.phone.adb("install", "-r", str(OUT / apk), timeout=180)
        for permission in self.phone.photo_permissions():
            self.phone.shell(f"pm grant {PACKAGE} android.permission.{permission}")

    def command(self, step, **arguments):
        chosen = "".join(f"-e {name} {value} " for name, value in arguments.items())
        return (f"am instrument -r -w -e step {step} -e serverUrl {SERVER} {chosen}"
                f"-e class {PACKAGE}.AppSteps {PACKAGE}.test/androidx.test.runner.AndroidJUnitRunner")

    def keep(self, lines):
        """The values of the step's report; a step that failed has none."""
        values = dict(line.split(": ", 1)[1].split("=", 1) for line in lines
                      if line.startswith("INSTRUMENTATION_STATUS: ") and "=" in line)
        self.secrets |= {values[name] for name in ("access", "refresh") if values.get(name, "none") != "none"}
        return values

    def step(self, name, **arguments):
        lines = self.phone.shell(self.command(name, **arguments), timeout=180).splitlines()
        values = self.keep(lines)
        assert "outcome" in values or name.startswith("refresh-killed"), "\n".join(lines)
        return values

    def sign_in(self, person="alice"):
        if not self.web:
            self.web = Browser()
            self.web.sign_in("alice", setup_token=operator_token(self.ctl, "admin", "setup-token"))
        running = subprocess.Popen(["adb", "shell", self.command("sign-in")], stdin=subprocess.DEVNULL,
                                   stdout=subprocess.PIPE, text=True)
        try:
            lines = []
            while not {"state", "challenge"} <= (asked := self.keep(lines)).keys():
                line = running.stdout.readline()
                assert line, "the sign-in step ended early:\n" + "\n".join(lines)
                lines.append(line.rstrip())
            location = Browser().sign_in(person, client_kind="android", return_to="/", code_challenge=asked["challenge"])
            self.code = location.split("code=", 1)[1].split("&", 1)[0]
            self.secrets.add(self.code)
            self.come_back(asked["state"])
            self.come_back(asked["state"])
            rest, _ = running.communicate(timeout=90)
        finally:
            running.kill()
        return self.keep(rest.splitlines())

    def come_back(self, state):
        # Without -W: Android 11 then waits for ever when the app is already on the screen.
        self.phone.shell("am start -a android.intent.action.VIEW -c android.intent.category.BROWSABLE "
                         f"-d 'com.zxsanny.drive://auth?code={self.code}&state={state}'")

    def found(self, where):
        """The secrets that occur in a file or folder of the phone."""
        return {secret for secret in self.secrets
                if self.phone.shell(f"grep -rlF -- '{secret}' {where} 2>/dev/null || true").strip()}

    def uploaded_files(self):
        """`{name: node_id}` of the phone's folder on the server; empty before the first backup made it."""
        drive = Drive(self.web)
        parent = drive.root()
        for name in ("Camera Uploads", "Pixel 9"):
            parent = self.children(drive, parent).get(name)
            if parent is None:
                return {}
        return self.children(drive, parent)

    @staticmethod
    def children(drive, parent):
        found, after = {}, ""
        while True:
            page = drive.ok(200, f"/api/v1/nodes/{parent}/children?limit=500{after}")
            found |= {item["name"]: item["node_id"] for item in page["items"]}
            if not page.get("next"):
                return found
            after = f"&after={page['next']}"

    def download(self, node_id):
        status, _, data = self.web.fetch(f"/api/v1/nodes/{node_id}/content")
        assert status == 200, status
        return data
