"""AZ-3992: the app's session against the real server and the phone's Keystore."""
import time

from android.phone import PACKAGE
from stackkit import advance_clock

ACCESS_TTL_SECONDS = 900
SERVER_CACHE_SECONDS = 2
REUSE_GRACE_SECONDS = 5
PRIVATE = f"/data/user/0/{PACKAGE}"
NOT_ALLOWED = "Backup is not allowed"
# The local transport rejects a package that has zero bytes to copy. Without the app's extraction rules the same backup
# copies its data (checked once with such a build, AZ-3992).
NOTHING_TO_SEND = "Transport rejected package because it wasn't able to process it at the time"


def expire_access(session):
    """The server goes on accepting a token it checked less than two real seconds ago, whatever the test clock says."""
    advance_clock(session.ctl, ACCESS_TTL_SECONDS + 1)
    time.sleep(SERVER_CACHE_SECONDS + 0.5)


def test_tokens_are_renewed_in_a_run_survive_a_kill_and_a_refused_one_signs_out(session):
    # Arrange
    first = session.tokens
    expire_access(session)

    # Act
    run = session.step("run")
    session.step("refresh-killed-before-the-store")
    after_kill = session.step("refresh")
    session.step("refresh-killed-before-the-store")
    advance_clock(session.ctl, REUSE_GRACE_SECONDS + 1)
    too_late = session.step("refresh")
    end = session.step("state")

    # Assert
    assert first["outcome"] == "signed in"
    assert run["outcome"] == "Completed"
    assert after_kill["outcome"] == "ok"
    assert len({first["refresh"], run["refresh"], after_kill["refresh"]}) == 3, "a rotation did not reach the vault"
    assert too_late["outcome"] == "TokenRejected"
    assert end["refresh"] == "none"


def test_tokens_are_in_no_log_file_or_backup_and_a_sign_out_without_a_network_removes_them(session):
    # Arrange
    phone = session.phone
    expire_access(session)
    session.step("run")
    stored = phone.shell(f"stat -c %s {PRIVATE}/no_backup/session").strip()

    # Act
    in_files = session.found(f"{PRIVATE} /data/user_de/0/{PACKAGE} /data/media/0")
    phone.shell("logcat -d -b all > /data/local/tmp/log.txt")
    in_log = session.found("/data/local/tmp/log.txt") - {session.code}
    code_in_log = phone.shell(f"grep -F -- '{session.code}' /data/local/tmp/log.txt || true").splitlines()
    processes = {line.split()[2] for line in code_in_log}
    system = phone.shell("pidof system_server").strip()
    cloud, transfer = back_up(phone, device_transfer=False), back_up(phone, device_transfer=True)
    phone.shell("svc wifi disable; svc data disable")
    signed_out = session.step("sign-out")

    # Assert
    assert int(stored) > 0 and len(session.secrets) == 5
    assert (in_files, in_log) == (set(), set())
    # Android 11 itself logs the whole address when it opens the app. The code is single-use and needs the verifier.
    assert processes == ({system} if phone.api() == 30 else set()), code_in_log
    assert cloud == NOT_ALLOWED
    assert transfer == (NOTHING_TO_SEND if phone.api() >= 31 else NOT_ALLOWED)
    assert (signed_out["outcome"], signed_out["refresh"]) == ("ok", "none")
    assert "No such file" in phone.shell(f"ls {PRIVATE}/no_backup/session 2>&1 || true")


def back_up(phone, device_transfer):
    """What Android's local transport says to a backup of the app, as a cloud backup or as a transfer to a new phone.
    From Android 12 a transfer ignores `allowBackup="false"` and only the extraction rules keep the data out."""
    phone.shell("bmgr enable true && bmgr transport com.android.localtransport/.LocalTransport")
    phone.shell(f"settings put secure backup_local_transport_parameters 'is_device_transfer={str(device_transfer).lower()}'")
    answer = phone.shell(f"bmgr backupnow {PACKAGE}", timeout=180)
    result = [line.split(" with result: ")[1] for line in answer.splitlines() if line.startswith(f"Package {PACKAGE} ")]
    assert len(result) == 1, answer
    return result[0].strip()
