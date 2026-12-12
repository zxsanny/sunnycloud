#!/usr/bin/env bash
# The release build of the settings window, in the profile that ships (`settings`: fat LTO, opt-level "s", strip,
# panic abort; ADR 012), and its size (AZ-3910 AC-2). No size limit is set yet (owner, E-25): the size is printed,
# added to the job summary when there is one, and written next to the binary for the artifact. The third-party notices
# of the window's and the daemon's crates go there too, as third-party-licences.txt (AZ-4622, owner decision D36): the
# file the window's "Open licences" opens. Needs cargo-about (install-tools.sh cargo-about).
# usage: desktop-build-settings.sh OUT_DIR
# Exit code: 0 built, 1 build failed, 2 usage.
set -euo pipefail

tag="[desktop-build-settings]"
[ "$#" -eq 1 ] || { echo "usage: $0 OUT_DIR" >&2; exit 2; }
out="$(mkdir -p "$1" && cd "$1" && pwd)"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$here/../../src"

command -v cargo-about >/dev/null || { echo "$tag FAILED: cargo-about is not on PATH (scripts/ci/install-tools.sh cargo-about)" >&2; exit 1; }
cargo build --locked --profile settings -p sunnycloud-settings
cp target/settings/sunnycloud-settings "$out/"
bytes="$(stat -c %s "$out/sunnycloud-settings")"
line="sunnycloud-settings $(uname -m) $(git rev-parse --short HEAD): $bytes bytes ($((bytes / 1024)) KiB)"
echo "$line" | tee "$out/size.txt"
if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
  echo "Settings window release binary: $line" >>"$GITHUB_STEP_SUMMARY"
fi
# cargo-about runs offline and the daemon's crates were not built here.
cargo fetch --locked
host="$(rustc -vV | awk -F': ' '$1 == "host" { print $2 }')"
notices="$out/third-party-licences.txt"
bash "$here/../licences/notices.sh" desktop "$notices" \
  -- -m src/desktop/settings/Cargo.toml --target "$host" \
  -- -m src/desktop/daemon/Cargo.toml --target "$host"
bash "$here/../licences/check-notices.sh" desktop "$notices"
echo "$tag OK"
