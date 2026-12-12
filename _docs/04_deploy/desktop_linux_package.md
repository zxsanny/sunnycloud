# Desktop app on Linux: what the system must have

The Linux package of the desktop app (the sync daemon and the settings window) depends on the items below. The packaging
task adds them to the package's dependency list; until then this page is the record.

## Folder selection (AC-17, AZ-3909)

The settings window never lists local folders itself: choosing a folder to sync always opens the system's folder dialog.
That dialog needs **one** of these:

- **An XDG desktop portal with a file chooser**: `xdg-desktop-portal` plus a backend that has one:
  `xdg-desktop-portal-gnome`, `xdg-desktop-portal-gtk` or `xdg-desktop-portal-kde`. The wlroots backend
  (`xdg-desktop-portal-wlr`, used on Sway and similar desktops) has no file chooser and does not count.
- **zenity**, in `PATH`.

And always:

- **`libdbus-1-3`** (Debian and Ubuntu name): the dialog library loads `libdbus-1.so.3` at run time. Without it,
  only zenity works.

Without either, the window stays usable and shows, where the folder is chosen: "This system has no folder dialog.
Install a desktop portal (xdg-desktop-portal with a file chooser) or zenity, then try again." It does not offer a
browser of its own.

Package hint: Debian and Ubuntu `Depends: libdbus-1-3, xdg-desktop-portal-gtk | xdg-desktop-portal-gnome |
xdg-desktop-portal-kde | zenity`.

Facts behind this page: `_docs/02_document/components/15_desktop_settings/description.md` section 7 (spike AZ-3884).

## Third-party notices (owner decision D36, AZ-4622)

The package installs `third-party-licences.txt` in the same folder as `sunnycloud-settings`: the window's About page
opens it from there with `xdg-open`. `scripts/ci/desktop-build-settings.sh` writes the file next to the release binary,
with the crates of the window and of the daemon.
