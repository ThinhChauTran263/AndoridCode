#!/usr/bin/env bash
# P4-03 NEEDS_DEVICE helper: end-to-end check of ExternalTermux on a REAL device.
# NOT executed by the swarm agent. Run manually once Termux (official F-Droid/GitHub build,
# SHA-256 verified against the published release) is installed by the device owner.
# Usage: needs-device-termux.sh <serial>   (RF8M718CK6F or emulator-5554; never emulator-5580)
set -euo pipefail
SERIAL="${1:?serial required (RF8M718CK6F | emulator-5554)}"
case "$SERIAL" in RF8M718CK6F|emulator-5554) ;; *) echo "refusing serial $SERIAL" >&2; exit 2 ;; esac
APP=dev.androidcode.app.sideload
APK="$(dirname "$0")/../../../android/app/build/outputs/apk/sideload/debug/app-sideload-debug.apk"
LOG="$(dirname "$0")/needs-device-$SERIAL-$(date +%Y%m%d%H%M%S).log"
{
  echo "== termux installed? =="; adb -s "$SERIAL" shell pm list packages com.termux
  echo "== install sideload debug =="; adb -s "$SERIAL" install -r "$APK"
  echo "== declared permission =="; adb -s "$SERIAL" shell dumpsys package "$APP" | grep -i 'com.termux.permission.RUN_COMMAND'
  echo "== MANUAL (inside Termux, by the user) =="
  echo "  1. pkg install -y openssh tmux && sshd   (paste AndroidCode one-tap command to add the key)"
  echo "  2. echo 'allow-external-apps = true' >> ~/.termux/termux.properties && termux-reload-settings"
  echo "  3. Grant 'Run commands in Termux environment' to AndroidCode (App info > Permissions)"
  echo "== listener on 8022 =="; adb -s "$SERIAL" shell "ss -ltn 2>/dev/null | grep 8022 || netstat -ltn 2>/dev/null | grep 8022" || true
} 2>&1 | tee "$LOG"
echo "Uninstall after the check: adb -s $SERIAL uninstall $APP  (and remove Termux if it was installed for this test)"
