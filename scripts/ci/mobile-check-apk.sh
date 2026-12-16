#!/usr/bin/env bash
# Checks one built APK (E-27/c18, AZ-4002 AC-1 and AC-2): minSdk 30, no `android:process` anywhere in the manifest (one
# process, 17 section 5), the library `libmobile_backup.so` for every ABI of the table, and the 16 KB alignment of
# every library in the APK (mobile-check-alignment.sh), and the third-party notices asset (check-notices.sh mobile). The library
# holds the vault core when MOBILE_VAULT=1 and nothing of it otherwise (AZ-4025).
# usage: mobile-check-apk.sh APK
set -euo pipefail

tag="[mobile-check-apk]"
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/mobile-common.sh"

apk="${1:?usage: mobile-check-apk.sh APK}"
[ -f "$apk" ] || fail "$apk does not exist"
aapt2="$(android_sdk)/build-tools/$BUILD_TOOLS_VERSION/aapt2"

echo "$tag step 1/6: minSdk"
badging="$("$aapt2" dump badging "$apk")"
echo "$badging" | grep -E "^(package|minSdkVersion|targetSdkVersion)"
echo "$badging" | grep -F "minSdkVersion:'30'" >/dev/null || fail "the APK does not declare minSdk 30"

echo "$tag step 2/6: one process"
manifest="$("$aapt2" dump xmltree --file AndroidManifest.xml "$apk")"
if echo "$manifest" | grep -F 'android:process' >/dev/null; then
  echo "$manifest" | grep -n -F 'android:process' >&2
  fail "the manifest sets android:process; the app must run in one process"
fi
echo "$tag no android:process attribute in the merged manifest"

echo "$tag step 3/6: one library per ABI"
entries="$(unzip -Z1 "$apk")"
for entry in "${ABI_TABLE[@]}"; do
  IFS=: read -r abi _ _ <<<"$entry"
  grep -Fx "lib/$abi/$library_file" <<<"$entries" >/dev/null || fail "lib/$abi/$library_file is not in the APK"
  echo "$tag lib/$abi/$library_file"
done

echo "$tag step 4/6: 16 KB alignment"
"$here/mobile-check-alignment.sh" "$apk"

echo "$tag step 5/6: the vault is in the v1.2 app only"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
unzip -q -d "$work" "$apk" "lib/*/$library_file"
for entry in "${ABI_TABLE[@]}"; do
  IFS=: read -r abi _ _ <<<"$entry"
  exports="$("$(ndk_bin)/llvm-nm" -D --defined-only "$work/lib/$abi/$library_file")"
  grep -F 'uniffi_mobile_backup_' <<<"$exports" >/dev/null || fail "lib/$abi/$library_file exports no mobile_backup"
  vault=0
  if grep -F 'vault' <<<"$exports" >/dev/null; then vault=1; fi
  [ "$vault" = "$MOBILE_VAULT" ] || fail "lib/$abi/$library_file: vault exports $vault, MOBILE_VAULT=$MOBILE_VAULT"
  echo "$tag lib/$abi/$library_file: $(stat -c %s "$work/lib/$abi/$library_file") bytes, vault exports: $vault"
done

echo "$tag step 6/6: third-party notices"
asset="assets/flutter_assets/${notices_file#"$mobile_dir/"}"
grep -Fx "$asset" <<<"$entries" >/dev/null || fail "$asset is not in the APK (run mobile-build-native.sh first)"
notices="$work/notices.txt"
unzip -p "$apk" "$asset" >"$notices"
bash "$repo_root/scripts/licences/check-notices.sh" mobile "$notices"
echo "$tag OK: $apk"
