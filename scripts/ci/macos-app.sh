#!/usr/bin/env bash
# Builds SunnyCloud.app: the daemon, the settings window and the daemon's launch agent (14 §5, AZ-3920).
# With SUNNYCLOUD_SIGN_IDENTITY (a "Developer ID Application" certificate of the keychain) the bundle is signed for
# other computers, and with SUNNYCLOUD_NOTARY_PROFILE too (made by `xcrun notarytool store-credentials`) it is
# notarised. Without them it is a development bundle. No credential is in the repository.
# usage: macos-app.sh OUT_DIR
# Exit code: 0 built, 1 failed, 2 usage.
set -euo pipefail

tag="[macos-app]"
[ "$#" -eq 1 ] || { echo "usage: $0 OUT_DIR" >&2; exit 2; }
[ "$(uname -s)" = Darwin ] || { echo "$tag FAILED: only macOS can build the bundle" >&2; exit 1; }
identity="${SUNNYCLOUD_SIGN_IDENTITY:-}"
profile="${SUNNYCLOUD_NOTARY_PROFILE:-}"
if [ -n "$profile" ] && [ -z "$identity" ]; then
  echo "$tag FAILED: a bundle is notarised only when it is signed (SUNNYCLOUD_SIGN_IDENTITY)" >&2
  exit 2
fi
if [ -n "$identity" ] && ! command -v cargo-about >/dev/null; then
  echo "$tag FAILED: a signed bundle carries the licence notices, and cargo-about is not on PATH" >&2
  exit 1
fi
out="$(mkdir -p "$1" && cd "$1" && pwd)"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$here/../../src"

cargo build --locked --release -p sunnycloud-daemon
cargo build --locked --profile settings -p sunnycloud-settings
version="$(cargo pkgid -p sunnycloud-daemon | sed 's/.*[#@]//')"
target="${CARGO_TARGET_DIR:-target}"

app="$out/SunnyCloud.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Library/LaunchAgents"
sed "s/@VERSION@/$version/" desktop/daemon/macos/Info.plist >"$app/Contents/Info.plist"
cp desktop/daemon/macos/com.zxsanny.drive.daemon.plist "$app/Contents/Library/LaunchAgents/"
cp "$target/release/sunnycloud-daemon" "$target/settings/sunnycloud-settings" "$app/Contents/MacOS/"
plutil -lint -s "$app/Contents/Info.plist" "$app/Contents/Library/LaunchAgents/com.zxsanny.drive.daemon.plist"

if command -v cargo-about >/dev/null; then
  host="$(rustc -vV | awk -F': ' '$1 == "host" { print $2 }')"
  # Not beside the programs: codesign takes every file of Contents/MacOS for code and refuses to sign the bundle.
  mkdir -p "$app/Contents/Resources"
  notices="$app/Contents/Resources/third-party-licences.txt"
  bash "$here/../licences/notices.sh" desktop "$notices" \
    -- -m src/desktop/settings/Cargo.toml --target "$host" \
    -- -m src/desktop/daemon/Cargo.toml --target "$host"
  bash "$here/../licences/check-notices.sh" desktop "$notices"
else
  echo "$tag no licence notices in this bundle: cargo-about is not on PATH"
fi

# Inside first: the signature of the bundle covers what is in it.
if [ -n "$identity" ]; then
  sign=(codesign --force --options runtime --timestamp --sign "$identity")
else
  sign=(codesign --force --sign -)
fi
"${sign[@]}" "$app/Contents/MacOS/sunnycloud-settings"
"${sign[@]}" "$app"
codesign --verify --deep --strict "$app"

if [ -n "$profile" ]; then
  zip="$out/SunnyCloud.zip"
  ditto -c -k --keepParent "$app" "$zip"
  xcrun notarytool submit "$zip" --keychain-profile "$profile" --wait
  xcrun stapler staple "$app"
  spctl --assess --type execute "$app"
  ditto -c -k --keepParent "$app" "$zip"
  echo "$tag OK: signed and notarised: $app"
elif [ -n "$identity" ]; then
  echo "$tag OK: signed, NOT notarised: $app"
else
  echo "$tag OK: development bundle, NOT signed for distribution and NOT notarised: $app"
fi
