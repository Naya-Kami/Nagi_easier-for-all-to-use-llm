#!/usr/bin/env bash
set -euo pipefail
sdk="$ANDROID_HOME/cmdline-tools/latest/bin"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$ANDROID_HOME/build-tools/35.0.0:$PATH"
image="system-images;android-35;google_apis;x86_64"
if [[ ! -w /dev/kvm ]]; then
  sudo setfacl -m "u:$(id -un):rw" /dev/kvm
fi
"$sdk/sdkmanager" "emulator" "platform-tools" "build-tools;35.0.0" "$image"
echo no | "$sdk/avdmanager" create avd -n nagi -k "$image" -d pixel_6 --force
adb start-server
emulator -avd nagi -no-window -gpu swiftshader_indirect -noaudio -no-boot-anim -no-snapshot -no-metrics -cores 2 -memory 3072 >/tmp/avd.log 2>&1 &
pid=$!
finish() {
  status=$?
  if ((status)); then
    tail -35 /tmp/avd.log
    adb logcat -d -b crash -t 70 || true
  fi
  adb emu kill || true
}
trap finish EXIT
for attempt in $(seq 1 180); do
  kill -0 "$pid"
  if [[ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]]; then break; fi
  sleep 2
done
test "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1
adb shell input keyevent 82
adb shell settings put global window_animation_scale 0
adb shell settings put global transition_animation_scale 0
adb shell settings put global animator_duration_scale 0
python3 .github/release/android.py
