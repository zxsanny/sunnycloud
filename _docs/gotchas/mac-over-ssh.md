---
title: The Mac is `ssh zxmac`; a non-login shell there lacks cargo, bun and brew on PATH, and `open` works in the signed-in session
applies_when: running anything on the Mac (macOS tasks, Safari measurements, Xcode builds)
source: 2026-12-12, loop 1, AZ-4005
---

- `ssh -o BatchMode=yes zxmac` from zxstation (the `Host zxmac` entry of `~/.ssh/config`, 192.168.88.11).
- Add to PATH: `$HOME/.cargo/bin:/opt/homebrew/bin:$HOME/.bun/bin`. macOS has no `timeout` or `setsid`.
- `open -a Safari URL` from ssh opens a window for the signed-in user; no automation permission is needed. It is a
  personal machine in use: check `uptime` before timing anything, and remove what a test leaves.
- A tab opened from ssh can sit suspended until Safari is brought forward (2026-12-12: the first run stopped after one
  parameter set). Make the page report progress; running `open` again brings it forward.
- Build copy: `~/sc-work` there, filled with `git ls-files -co --exclude-standard src scripts licences | rsync -a
  --files-from=- ./ zxmac:sc-work/`. `/bin/bash` is 3.2: scripts that run there avoid bash 4 features.
  No `< /dev/null` on that rsync: it replaces the file list, nothing is copied and the Mac builds old code. A file
  renamed or deleted here stays there; remove it by hand.
- The ssh shell is zsh, which has a `log` builtin: read the system log with `/usr/bin/log`.
- An ssh session cannot read `~/Documents` or iCloud Drive (macOS privacy). To test access, run the program as a
  LaunchAgent from a `.app` in the user's `gui` domain; its first look at Documents, Desktop or Downloads shows a prompt
  on the Mac's screen, so tell the owner which button to click before it appears.
- A temp folder is under `/var`, a link to `/private/var`, and FSEvents reports real paths: compare paths from a file
  watcher with the real path of the watched folder.
