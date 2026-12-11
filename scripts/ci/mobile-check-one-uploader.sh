#!/usr/bin/env bash
# The app has one uploader, the Rust one (AC-52, ADR-013, AZ-3995 AC-2): no Kotlin or Dart source of the app names an
# upload route of the server or an HTTP client, and only BackupRunner starts a run. The generated bindings are not read.
# usage: mobile-check-one-uploader.sh [mobile directory]
set -euo pipefail

tag="[mobile-check-one-uploader]"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
mobile="${1:-$repo/src/mobile}"
kotlin="$mobile/android/app/src/main/kotlin/org"
routes='/api/v1/|staged-uploads|commits:batch'
clients='HttpURLConnection|URLConnection|java\.net\.http|okhttp|retrofit|ktor|HttpClient|package:http/|package:dio'

files="$(find "$mobile/lib" "$kotlin" -name '*.dart' -o -name '*.kt' | sort)"
[ -f "$kotlin/sunnycloud/backup/BackupRunner.kt" ] || { echo "$tag FAILED: BackupRunner.kt is not under $kotlin" >&2; exit 1; }
echo "$tag reading $(wc -l <<<"$files") Kotlin and Dart files"

bad=0
found() { # found <what> <matches>
  [ -z "$2" ] || { echo "$tag $1:" >&2; echo "$2" >&2; bad=1; }
}
matches() { xargs -d '\n' grep -nE "$1" /dev/null <<<"$files" || [ $? -eq 123 ]; } # 123: no file matched
found "an upload route of the server" "$(matches "$routes")"
found "an HTTP client" "$(matches "$clients")"
found "a run started outside BackupRunner" "$(matches '\brunBackup\(' | grep -v '/BackupRunner\.kt:' || true)"
[ "$bad" -eq 0 ] || { echo "$tag FAILED: the Rust core is the only uploader of the app" >&2; exit 1; }
echo "$tag OK: one uploader"
