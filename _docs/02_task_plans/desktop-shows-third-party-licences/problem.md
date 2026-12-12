# The desktop app ships its third-party notices

Seeded from `queue_item.md` beside this file (loop 1, claimed 2026-12-12). One task, AZ-4622.

The desktop app has no Linux package yet (`_docs/04_deploy/desktop_linux_package.md` records what the packaging task
must do). The notices file is therefore written beside the release binary, the settings window opens it from the folder
it runs from, and the package note records that the package installs it there.
