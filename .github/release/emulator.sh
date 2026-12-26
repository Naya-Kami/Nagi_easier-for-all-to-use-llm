#!/usr/bin/env bash
set -euo pipefail
sdk="$ANDROID_HOME/cmdline-tools/latest/bin"
export PATH="$ANDROID_HOME/platform-tools:$ANDROID_HOME/emulator:$ANDROID_HOME/build-tools/35.0.0:$PATH"
image="system-images;android-${API_LEVEL:-35};google_apis;x86_64"
if [[ ! -w /dev/kvm ]]; then
  sudo setfacl -m "u:$(id -un):rw" /dev/kvm
fi
echo "::notice::Setting up $image"
packages=("build-tools;35.0.0" "$image")
if [[ ! -x "$ANDROID_HOME/emulator/emulator" ]]; then packages+=("emulator"); fi
if [[ ! -x "$ANDROID_HOME/platform-tools/adb" ]]; then packages+=("platform-tools"); fi
timeout 600 "$sdk/sdkmanager" "${packages[@]}"
echo "::notice::Android system image installed"
export ANDROID_USER_HOME="$RUNNER_TEMP/android-user"
export ANDROID_AVD_HOME="$ANDROID_USER_HOME/avd"
mkdir -p "$ANDROID_AVD_HOME"
dir="$ANDROID_AVD_HOME/nagi.avd"
echo no | "$sdk/avdmanager" create avd -n nagi -k "$image" -d pixel_6 -p "$dir" --force
"$sdk/avdmanager" list avd
test -s "$dir/config.ini"
# Ensure the locator uses the explicit AVD path even when the command-line
# tools and the emulator disagree about the default config directory.
printf 'avd.ini.encoding=UTF-8\npath=%s\ntarget=android-%s\n' "$dir" "$API_LEVEL" > "$ANDROID_AVD_HOME/nagi.ini"
emulator -list-avds
emulator -list-avds | grep -x nagi
adb start-server
emulator -avd nagi -no-window -gpu swiftshader -no-audio -no-boot-anim -no-snapshot -no-metrics -cores 2 -memory 3072 >/tmp/avd.log 2>&1 &
pid=$!
finish() {
  status=$?
  if ((status != 0)); then
    tail -35 /tmp/avd.log
    timeout 8 adb logcat -d -b crash -t 70 || true
  fi
  timeout 8 adb emu kill || true
}
trap finish EXIT
for attempt in $(seq 1 180); do
  if ! kill -0 "$pid" 2>/dev/null; then exit 1; fi
  if [[ "$(timeout 5 adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" == 1 ]]; then break; fi
  sleep 2
done
test "$(adb shell getprop sys.boot_completed | tr -d '\r')" = 1
echo "::notice::Emulator has booted"
adb shell input keyevent 82
adb shell settings put global window_animation_scale 0
adb shell settings put global transition_animation_scale 0
adb shell settings put global animator_duration_scale 0
python3 .github/release/android.py
