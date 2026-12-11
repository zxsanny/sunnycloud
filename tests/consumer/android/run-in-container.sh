#!/usr/bin/env bash
# Entry command of the `android-emulator` container (tests/compose.test.yml; started by tests/run.sh): a fresh virtual
# phone of API E2E_ANDROID_IMAGE, the stack's root certificate as a user certificate, the release app, the snapshot
# `clean` that every test starts from, Appium, then pytest with the given arguments (default: every test here).
set -euo pipefail

api="$E2E_ANDROID_IMAGE"
out="$E2E_RESULTS_DIR/android"
export PATH="$ANDROID_HOME/emulator:$ANDROID_HOME/platform-tools:$PATH"
export ANDROID_AVD_HOME="$out/avd" ANDROID_USER_HOME=/tmp/home/.android APPIUM_HOME=/tmp/appium
export JAVA_HOME=/usr/lib/jvm/java-21-openjdk-amd64

log() { printf '[android %s] %s\n' "$(date +%T)" "$*"; }
die() { log "ERROR: $*" >&2; tail -n 40 "$out/emulator.log" >&2; exit 1; }
guest() { timeout 60 adb shell "$@" </dev/null; }

image="system-images/android-$api/google_apis/x86_64"
[[ -d "$ANDROID_HOME/$image" ]] || { log "ERROR: the SDK has no $image; install it with sdkmanager" >&2; exit 1; }
[[ -w /dev/kvm ]] || { log "ERROR: /dev/kvm is not usable here" >&2; exit 1; }

mkdir -p "$ANDROID_USER_HOME"
rm -rf "$ANDROID_AVD_HOME"
mkdir -p "$ANDROID_AVD_HOME/phone.avd"
printf 'avd.ini.encoding=UTF-8\npath=%s\ntarget=android-%s\n' "$ANDROID_AVD_HOME/phone.avd" "$api" > "$ANDROID_AVD_HOME/phone.ini"
cat > "$ANDROID_AVD_HOME/phone.avd/config.ini" <<CONFIG
abi.type=x86_64
hw.cpu.arch=x86_64
hw.cpu.ncore=4
hw.ramSize=4096
hw.lcd.width=1080
hw.lcd.height=2400
hw.lcd.density=420
hw.keyboard=yes
hw.gpu.enabled=yes
hw.gpu.mode=swiftshader_indirect
disk.dataPartition.size=16G
image.sysdir.1=$image/
tag.id=google_apis
CONFIG

log "starting the emulator, API $api"
: > "$out/emulator.log"
bash /app/android/emulator.sh &
emulator_pid=$!
stop_emulator() { kill "$emulator_pid" 2>/dev/null || true; wait "$emulator_pid" || true; }
trap 'stop_emulator; rm -rf "$ANDROID_AVD_HOME"' EXIT

started=$SECONDS
until [[ "$(guest getprop sys.boot_completed 2>/dev/null)" == 1 ]]; do # fallback probe: refused until adbd is up
  kill -0 "$emulator_pid" || die "the emulator ended during the boot"
  (( SECONDS - started < 300 )) || die "the emulator did not boot in 300 s"
  (( (SECONDS - started) % 10 < 2 )) && log "booting, $((SECONDS - started)) s"
  sleep 2
done
log "booted in $((SECONDS - started)) s"

timeout 30 adb root
timeout 60 adb wait-for-device
guest settings put global window_animation_scale 0
guest settings put global transition_animation_scale 0
guest settings put global animator_duration_scale 0

# The stack's root as a certificate the user added in the settings, as for a self-hosted server with a private CA. The
# folder is the same on every API level, and a browser on the phone accepts it too.
store=/data/misc/user/0/cacerts-added
name="$(openssl x509 -subject_hash_old -noout -in "$SSL_CERT_FILE").0"
adb push "$SSL_CERT_FILE" "/data/local/tmp/$name"
guest "mkdir -p $store && mv /data/local/tmp/$name $store/ && chown -R system:system $store && chmod 755 $store && chmod 644 $store/$name && restorecon -R $store"
log "the stack's root certificate is a user certificate ($name)"

timeout 180 adb install "$out/app-release.apk"
# A snapshot of a phone that has not joined its Wi-Fi yet stays without a network after every load.
started=$SECONDS
until guest ping -c 1 -W 1 sunnycloud.test >/dev/null; do
  (( SECONDS - started < 60 )) || die "the phone does not reach the server 60 s after its boot"
  sleep 1
done
log "the phone reaches the server"
timeout 120 adb emu avd snapshot save clean
log "snapshot 'clean' saved"
stop_emulator # every test starts its own from the snapshot (Phone.reset)

# Appium wants to write into its home; the packages themselves are in the read-only image.
mkdir -p "$APPIUM_HOME/node_modules"
cp /appium/package.json "$APPIUM_HOME/"
ln -s /appium/node_modules/* "$APPIUM_HOME/node_modules/"
node /appium/node_modules/appium/index.js server --address 127.0.0.1 --port 4723 > "$out/appium.log" 2>&1 </dev/null &
started=$SECONDS
until (exec 3<>/dev/tcp/127.0.0.1/4723) 2>/dev/null; do # fallback probe: refused until Appium listens
  (( SECONDS - started < 60 )) || { tail -n 20 "$out/appium.log" >&2; die "Appium does not listen after 60 s"; }
  sleep 1
done

(( $# )) || set -- android
rc=0
cd /app
PYTHONPATH=/app:/app/plugin pytest -v --tb=short -p e2e_report "$@" </dev/null || rc=$?
exit "$rc"
