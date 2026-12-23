"""AZ-4027: the vault tab of the v1.2 app, over the real core, the real server and Android's own file dialogs.

Only for a stack with the vault: `MOBILE_VAULT=1 E2E_API_VARIANT=vault tests/run.sh --profile android-emu`."""
import hashlib
import os
import random
import re
from html import unescape

import pytest

from android.phone import OUT
from android.test_photos import SAMPLE
from stackkit import Browser, Drive

pytestmark = pytest.mark.skipif(os.environ.get("E2E_API_VARIANT") != "vault", reason="the vault comes with v1.2")

MIB = 1024 * 1024
PASSPHRASE = "tidal mosaic harbor cactus ripple"
RECOVERY_KEY = re.compile(r"(?:[0-9A-Z]{4}\s+){13}[0-9A-Z]{4}")
DOWNLOADS = "/data/media/0/Download"


class VaultTab:
    """The vault tab of the signed-in app, and what the server has of the vault."""

    def __init__(self, session):
        self.phone, self.drive = session.phone, Drive(session.web)

    def open(self):
        self.phone.start_app()
        self.phone.tap("Tab 2 of 3")

    def fill(self, number, text):
        """Types into one of the fields on the screen, instead of what is in it."""
        fields = [node for node in self.phone.elements() if "android.widget.EditText" in node]
        left, top, right, bottom = map(int, re.search(r'bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', fields[number]).groups())
        self.phone.shell(f"input tap {(left + right) // 2} {(top + bottom) // 2}; input keyevent MOVE_END; "
                         f"input keyevent {'DEL ' * 60}; input text '{text.replace(' ', '%s')}'")

    def create(self, passphrase=PASSPHRASE, name=None):
        """Makes a vault and answers its recovery key, read from the screen. The first one is called "Vault" without
        being asked; a further one needs a `name`."""
        self.phone.tap("New vault" if name else "Create a vault")
        self.phone.see("Suggested for you")
        self.fill(0, passphrase)
        self.fill(1, passphrase)
        self.scroll("down")
        if name:
            self.fill(-1, name)
        self.phone.tap("Create the vault")
        return self.write_key_down()

    def scroll(self, to):
        """To the end of the form or back to its start: it is longer than the screen. The finger stays above the keyboard."""
        start, end = (1200, 500) if to == "down" else (500, 1200)
        self.phone.shell(f"for i in 1 2 3; do input swipe 540 {start} 540 {end} 300; done")

    def write_key_down(self):
        self.phone.see("I have written it down")
        key = RECOVERY_KEY.search(unescape("\n".join(self.phone.last_screen))).group(0)
        self.phone.tap("I have written it down")
        self.phone.tap("Open the vault")
        self.phone.see("Add a file")
        return "-".join(key.split())

    def unlock(self, secret):
        self.phone.see("The vault is locked")
        self.fill(0, secret)
        self.phone.tap("Open")

    def put_in_downloads(self, name, data):
        local = OUT / "vault-file"
        local.write_bytes(data)
        self.phone.adb("push", str(local), f"/sdcard/Download/{name}", timeout=180)
        local.unlink()
        self.phone.shell(f"content call --uri content://media --method scan_file --arg '/storage/emulated/0/Download/{name}'")

    def add(self, name):
        self.phone.tap("Add a file")
        self.phone.tap(name)

    def save(self, name):
        self.phone.tap(f"Actions for {name}")
        self.phone.tap("Save to this phone")
        self.phone.tap("SAVE")

    def saved_hash(self, name):
        answer = self.phone.shell(f"sha256sum '{DOWNLOADS}/{name}' 2>/dev/null || true").split()
        return answer[0] if answer else None

    def root(self):
        return self.drive.ok(200, "/api/v1/vaults")["items"][0]["root_node_id"]

    def on_the_server(self):
        return self.drive.ok(200, f"/api/v1/nodes/{self.root()}/children?limit=500")["items"]


@pytest.fixture
def vault(session):
    tab = VaultTab(session)
    tab.open()
    return tab


def seeded(seed, size):
    return random.Random(seed).randbytes(size)


def test_a_vault_is_made_with_the_rules_of_the_core_and_opened_again_in_both_ways(vault):
    phone = vault.phone
    # Act, Assert: too short, too weak, then a suggested one.
    phone.tap("Create a vault")
    phone.see("Suggested for you")
    words = re.search(r"Suggested for you\n([a-z-]+(?: [a-z-]+){5})", unescape("\n".join(phone.last_screen))).group(1)
    for refused, reason in (("short phras", "Use at least 12 characters."), ("password1234", "Too easy to guess.")):
        vault.fill(0, refused)
        vault.fill(1, refused)
        vault.scroll("down")
        phone.tap("Create the vault")
        vault.scroll("up")
        phone.see(reason)
    phone.tap("Use this one")
    vault.scroll("down")
    phone.tap("Create the vault")
    recovery_key = vault.write_key_down()
    assert not RECOVERY_KEY.search(" ".join(phone.last_screen)), "the key left the screen with its page"

    phone.tap("Lock")
    vault.unlock("not the passphrase")
    phone.see("This passphrase does not open the vault.")
    vault.unlock(words)
    phone.tap("Lock")
    phone.tap("Use the recovery key")
    vault.unlock(recovery_key)
    phone.see("Add a file")


def test_each_of_two_vaults_opens_from_the_list_with_its_own_passphrase(vault):
    phone, second = vault.phone, "walnut copper violin glacier orbit"
    # Arrange: the page of a locked vault leads back to the list.
    vault.create()
    phone.tap("Lock")
    phone.see("The vault is locked")
    phone.tap("Back")

    # Act
    vault.create(second, name="Family")
    phone.tap("Lock")
    vault.unlock(PASSPHRASE)
    phone.see("This passphrase does not open the vault.")
    vault.unlock(second)
    phone.see("Add a file")
    phone.tap("Lock")
    phone.tap("Back")
    phone.tap("Open Vault")
    vault.unlock(PASSPHRASE)

    # Assert
    phone.see("Add a file")
    roots = [item["root_node_id"] for item in vault.drive.ok(200, "/api/v1/vaults")["items"]]
    names = [vault.drive.ok(200, f"/api/v1/nodes/{root}")["name"] for root in roots]
    assert names == ["Vault", "Family"]


def test_a_vault_that_somebody_shares_is_only_read_until_its_owner_lets_it_be_changed(session):
    phone, vault = session.phone, VaultTab(session)
    # Arrange: Alice makes a vault with a file; Bob gets it to view and signs in on the phone.
    vault.put_in_downloads("lake.pdf", seeded("lake", 300_000))
    vault.open()
    vault.create()
    vault.add("lake.pdf")
    phone.see("Actions for lake.pdf")
    invite = vault.drive.ok((200, 201), "/api/v1/admin/invites", "POST", {"note": "bob"})["token"]
    bob = Browser()
    bob.sign_in("bob", invite_token=invite)
    member = f"/api/v1/nodes/{vault.root()}/members/{Drive(bob).ok(200, '/api/v1/accounts/me')['id']}"
    vault.drive.ok(200, member, "PUT", {"role": "viewer"})
    session.step("sign-out")
    session.sign_in("bob")

    # Act, Assert: Bob reads it and has nothing to change it with.
    vault.open()
    phone.see("Shared with you")
    phone.see("Can view")
    phone.tap("Open Vault")
    vault.unlock(PASSPHRASE)
    phone.tap("Actions for lake.pdf")
    phone.see("Save to this phone")
    shown = unescape("\n".join(phone.last_screen))
    assert not [action for action in ("Add a file", "Rename", "Delete") if action in shown], shown
    phone.shell("input keyevent BACK")
    phone.tap("Lock")

    # Act, Assert: with the right to edit he adds a file.
    vault.drive.ok(200, member, "PUT", {"role": "editor"})
    vault.put_in_downloads("from-bob.pdf", seeded("bob", 200_000))
    phone.tap("Back")
    vault.open()
    phone.see("Can edit")
    phone.tap("Open Vault")
    vault.unlock(PASSPHRASE)
    vault.add("from-bob.pdf")
    phone.see("Actions for from-bob.pdf")
    assert len(vault.on_the_server()) == 2


def test_a_file_goes_in_and_comes_out_and_the_server_has_only_ciphertext(vault):
    phone = vault.phone
    # Arrange
    content = seeded("ten", 10 * MIB)
    vault.put_in_downloads("medical-records.zip", content)
    vault.create()

    # Act
    vault.add("medical-records.zip")
    phone.see("Actions for medical-records.zip", seconds=120)
    phone.shell(f"rm {DOWNLOADS}/medical-records.zip")
    [stored] = vault.on_the_server()
    _, _, served = vault.drive.browser.fetch(f"/api/v1/nodes/{stored['node_id']}/content")
    vault.save("medical-records.zip")
    phone._until(lambda: vault.saved_hash("medical-records.zip") == hashlib.sha256(content).hexdigest(), 60, "the saved file")

    # Assert
    assert "medical" not in stored["name"]
    assert len(served) > len(content)
    assert content[:64] not in served and content[-64:] not in served


def test_too_large_and_exchanged_files_are_refused_in_plain_words_and_nothing_is_saved(vault, stack_ctl):
    phone = vault.phone
    # Arrange
    vault.put_in_downloads("holiday.mov", bytes(101 * MIB))
    for name in ("passport.pdf", "will.pdf"):
        vault.put_in_downloads(name, seeded(name, 300_000))
    vault.create()
    for name in ("passport.pdf", "will.pdf"):
        vault.add(name)
        phone.see(f"Actions for {name}")
        phone.shell(f"rm {DOWNLOADS}/{name}")

    # Act
    vault.add("holiday.mov")
    phone.see("holiday.mov was not added. It is 106 MB. A file in the vault can be up to 100 MB.")
    files = [item["node_id"] for item in vault.on_the_server()]
    assert len(files) == 2
    assert stack_ctl.call("vault-swap", first=files[0], second=files[1]) == {"swapped": 2}
    vault.save("passport.pdf")

    # Assert
    phone.see("passport.pdf was not saved. It was changed or damaged on the server.")
    assert vault.saved_hash("passport.pdf") is None


def test_a_photo_is_never_backed_up_into_the_vault(session):
    phone, tab = session.phone, VaultTab(session)
    # Arrange
    tab.open()
    tab.create()

    # Act
    phone.put_photo("DCIM/Camera/new.jpg", SAMPLE.read_bytes() + b"new")
    session.step("run")

    # Assert
    assert "new.jpg" in session.uploaded_files()
    assert tab.on_the_server() == []
