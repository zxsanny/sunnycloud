#!/usr/bin/env bash
# Every step of the phone's sign-in has a caller in the app's own code (AZ-3672 AC-5): the browser's return reaches
# `exchangeCode`, the address check and the sign-out are commands of the status channel, the core gets the token vault as
# its session store, and the Rust session renews tokens through `on_rotated`. Tests, test steps and the generated
# bindings are not read. The channel schema is kept free of token fields by NoTokenCrossingTest and no_token_schema_test.
# usage: mobile-check-sign-in-callers.sh [src directory]
set -euo pipefail

tag="[mobile-check-sign-in-callers]"
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
src="${1:-$repo/src}"
app="$src/mobile/android/app/src/main/kotlin/org/sunnycloud/backup"
core="$src/mobile_backup/src"

bad=0
calls() { # calls <file> <pattern> <what>
  grep -qE "$2" "$1" || { echo "$tag missing: $3 (no match for '$2' in ${1#"$src"/})" >&2; bad=1; }
}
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
[ "$bad" -eq 0 ] || { echo "$tag FAILED: a step of the sign-in has no caller in the app" >&2; exit 1; }
echo "$tag OK: every sign-in step has a caller"
