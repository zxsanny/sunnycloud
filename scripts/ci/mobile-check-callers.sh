#!/usr/bin/env bash
# Every step of the phone's sign-in and backup has a caller in the app's own code. Tests, test steps and the generated
# bindings are not read. The other half of the wiring rules is in mobile-check-one-uploader.sh (no second upload path).
# Sign-in (AZ-3672 AC-5): the browser's return reaches `exchangeCode`, the address check and the sign-out are channel
#   commands, the core is built over the token vault, and the Rust session renews tokens through `on_rotated`.
# Backup (AZ-3673 AC-6): the app opening, the photo trigger, the catch-up and the large backup each reach `backUp`, which
#   runs `BackupRunner`, which calls `runBackup`; the runner's changes reach Flutter as snapshots on the status
#   EventChannel. That `run_backup` reads the photo source and uploads is proved by the core's tests.
# usage: mobile-check-callers.sh [src directory]
set -euo pipefail

tag="[mobile-check-callers]"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
src="${1:-$repo/src}"
app="$src/mobile/android/app/src/main/kotlin/org/sunnycloud/backup"
core="$src/mobile_backup/src"

bad=0
missing() { echo "$tag missing: $1" >&2; bad=1; }
calls() { # calls <file> <pattern> <what>
  grep -qE "$2" "$1" || missing "$3 (no match for '$2' in ${1#"$src"/})"
}
body_of() { # body_of <file> <declaration>: the lines from the declaration to the next top-level declaration
  awk -v start="$2" 'index($0, start) == 1 { on = 1; print; next } on && /^(class|fun|suspend fun|private|object) / { exit } on' "$1"
}
calls_in() { # calls_in <file> <declaration> <pattern> <what>
  # Not a pipe: grep -q stops at the match, awk then dies writing the rest, and pipefail calls that a miss.
  grep -qE "$3" <<<"$(body_of "$1" "$2")" || missing "$4 (no match for '$3' in '$2' of ${1#"$src"/})"
}

# Sign-in
calls "$app/AuthReturn.kt" 'signInReturned\(' "the browser's return handed to the sign-in"
calls "$app/BackupApplication.kt" 'browserSignIn\.returned\(' "the return handed to SignIn"
calls "$app/SignIn.kt" 'core\.exchangeCode\(' "the one-time code exchanged by the core"
calls "$app/StatusChannel.kt" 'core\.setServer\(' "the server address checked by the core"
calls "$app/StatusChannel.kt" 'core\.signOut\(' "the sign-out through the core"
calls "$app/TokenVault.kt" '\) : SessionStore \{' "the token vault as the core's session store"
calls "$app/BackupApplication.kt" 'BackupCore\(.*\bvault\b' "the core built over the token vault"
calls "$core/session.rs" 'impl CredentialProvider for SessionCredentials' "the session as the credential provider of sync-core"
calls "$core/session.rs" 'fn on_rotated\(' "renewed tokens stored through on_rotated"
calls "$core/backup_core.rs" 'SessionCredentials' "the core's client built over the session credentials"

# Backup
calls "$app/MainActivity.kt" '\.opened\(this\)' "the app opening reported to the application"
calls "$app/BackupApplication.kt" 'schedule\.start\(\)' "the opened app starting the schedule"
calls_in "$app/BackupWork.kt" '    fun start()' 'request\(Trigger\.APP_OPEN\)' "the app opening asking for a run"
calls_in "$app/BackupWork.kt" 'class MediaTriggerWorker' 'request\(Trigger\.MEDIA_CHANGE\)' "the photo trigger asking for a run"
calls_in "$app/BackupWork.kt" 'class CatchUpWorker' 'request\(Trigger\.CATCH_UP\)' "the catch-up asking for a run"
calls_in "$app/BackupWork.kt" 'class BackupWorker' 'app\.backUp\(' "the asked run reaching backUp"
calls_in "$app/LargeBackup.kt" 'class LargeBackup(' 'app\.backUp\(Trigger\.FIRST_SYNC' "the large backup reaching backUp"
calls_in "$app/BackupWork.kt" 'suspend fun BackupApplication.backUp' 'runner\.run\(' "backUp running the runner"
calls "$app/BackupRunner.kt" 'core\.runBackup\(' "the runner calling the core's run_backup"
calls "$app/BackupApplication.kt" 'BackupRunner\(.*changed = \{ statusChannel\.publish\(\) \}' "the runner's changes published"
calls_in "$app/StatusChannel.kt" '    fun publish()' 'events\.success\(snapshot\(\)\)' "a snapshot sent on the status EventChannel"
calls "$app/StatusChannel.kt" 'EventChannel\(messenger, Channels\.STATUS\)' "the status EventChannel registered"
[ "$bad" -eq 0 ] || { echo "$tag FAILED: a step of the sign-in or the backup has no caller in the app" >&2; exit 1; }
echo "$tag OK: every sign-in and backup step has a caller"
