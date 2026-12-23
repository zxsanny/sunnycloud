"""AZ-3996: a server that only a certificate the user added vouches for. The stack's root is such a certificate on the
virtual phone (run-in-container.sh); the warning at sign-in is passed in every sign-in test (`Phone.sign_in`)."""
from android.phone import TRUST_WARNING
from android.test_photos import SAMPLE


def test_the_settings_warn_about_the_server_also_after_the_app_was_killed(automatic):
    phone = automatic.phone
    phone.start_app()
    phone.tap("Settings")
    phone.see("When to back up")
    phone.scroll_down()
    phone.see(TRUST_WARNING)

    # Act
    phone.kill_at([0])
    phone.tap("Settings")
    phone.see("When to back up")
    phone.scroll_down()

    # Assert
    phone.see(TRUST_WARNING)


def test_a_removed_certificate_stops_the_backup_and_the_status_says_why(automatic):
    phone = automatic.phone
    phone.start_app()
    phone.see("No photos to back up yet")

    # Act
    phone.remove_user_certificates()
    phone.add_photos(3, SAMPLE)

    # Assert
    phone.see("Last error: server unreachable", seconds=120)
    assert automatic.uploaded_files() == {}
