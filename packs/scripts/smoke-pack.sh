#!/usr/bin/env bash
# Runtime Pack emulator smoke test (P4-02).
#
# Runs on a CI host with an x86_64 google_apis (non-Play) emulator attached via adb.
# Installs every pack-*-x86_64.tar.zst into the immutable sideload prefix and runs the
# bundled binaries. Requires `adb root` (google_apis images allow it) and zstd on the host.
#
# Usage: smoke-pack.sh <dir-with-pack-archives> [adb-serial]
set -euo pipefail

DIST="${1:?usage: smoke-pack.sh <dist-dir> [adb-serial]}"
SERIAL="${2:-}"
PKG="dev.androidcode.app.sideload"
PREFIX="/data/data/${PKG}/files/usr"

ADB=(adb)
if [[ -n "${SERIAL}" ]]; then
  ADB=(adb -s "${SERIAL}")
fi

WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT

"${ADB[@]}" wait-for-device
"${ADB[@]}" root >/dev/null 2>&1 || true
"${ADB[@]}" wait-for-device
"${ADB[@]}" shell setenforce 0 >/dev/null 2>&1 || true

"${ADB[@]}" shell "rm -rf /data/data/${PKG} && mkdir -p ${PREFIX}"

installed=()
shopt -s nullglob
for archive in "${DIST}"/pack-*-x86_64.tar.zst; do
  name="$(basename "${archive}" .tar.zst)"
  pack="${name#pack-}"
  pack="${pack%%-*}"
  echo "[smoke] installing ${name}"
  zstd -d -f "${archive}" -o "${WORK}/${name}.tar"
  "${ADB[@]}" push "${WORK}/${name}.tar" "/data/local/tmp/${name}.tar" >/dev/null
  "${ADB[@]}" shell "tar -xf /data/local/tmp/${name}.tar -C ${PREFIX} && rm -f /data/local/tmp/${name}.tar"

  # Apply SYMLINKS.txt (<target>←<relative_link_path>), same contract as PackInstaller.
  if "${ADB[@]}" shell "test -f ${PREFIX}/SYMLINKS.txt"; then
    "${ADB[@]}" pull "${PREFIX}/SYMLINKS.txt" "${WORK}/SYMLINKS.txt" >/dev/null
    python3 - "${WORK}/SYMLINKS.txt" "${PREFIX}" > "${WORK}/links.sh" <<'PY'
import sys
src, prefix = sys.argv[1], sys.argv[2]
for line in open(src, encoding="utf-8"):
    line = line.rstrip("\n")
    if not line:
        continue
    target, rel = line.split("←", 1)
    print("mkdir -p \"$(dirname '%s/%s')\" && ln -sf '%s' '%s/%s'" % (prefix, rel, target, prefix, rel))
PY
    "${ADB[@]}" push "${WORK}/links.sh" /data/local/tmp/links.sh >/dev/null
    "${ADB[@]}" shell "sh /data/local/tmp/links.sh && rm -f /data/local/tmp/links.sh ${PREFIX}/SYMLINKS.txt"
  fi
  installed+=("${pack}")
done

if (( ${#installed[@]} == 0 )); then
  echo "FAIL: no pack-*-x86_64.tar.zst found in ${DIST}" >&2
  exit 1
fi

run_on_device() {
  local label="$1"; shift
  echo "[smoke] ${label}: $*"
  "${ADB[@]}" shell "export PATH=${PREFIX}/bin:\$PATH LD_LIBRARY_PATH=${PREFIX}/lib HOME=/data/data/${PKG}/files/home; mkdir -p \$HOME; $*"
}

has_pack() {
  local want="$1" p
  for p in "${installed[@]}"; do
    [[ "${p}" == "${want}" ]] && return 0
  done
  return 1
}

if has_pack base; then
  run_on_device base "bash -c 'echo smoke-ok' | grep -q smoke-ok"
  run_on_device base "git --version"
  run_on_device base "ssh -V"
fi
if has_pack node; then
  run_on_device node "node --version"
fi
if has_pack python; then
  run_on_device python "python --version"
fi

echo "PASS: smoke test (packs: ${installed[*]}) on API $("${ADB[@]}" shell getprop ro.build.version.sdk | tr -d '\r')"
