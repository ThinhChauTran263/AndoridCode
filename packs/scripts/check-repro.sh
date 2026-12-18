#!/usr/bin/env bash
# Reproducibility gate for build-packs.sh (P4-02): the same sysroot built twice, with a changed
# file mtime in between, must give a byte-identical .tar.zst. Fails on empty/missing archives
# so a broken toolchain can never look like a pass.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
WORK="$(mktemp -d)"
trap 'rm -rf "${WORK}"' EXIT

SYS="${WORK}/sys/x86_64/base"
mkdir -p "${SYS}/bin" "${SYS}/etc" "${SYS}/lib" "${WORK}/out1" "${WORK}/out2"
printf 'echo hi\n' > "${SYS}/bin/hello"
printf 'k=v\n' > "${SYS}/etc/conf"
printf 'data\n' > "${SYS}/lib/libdata.txt"
ln -s hello "${SYS}/bin/hi"

build() {
  bash "${ROOT}/packs/scripts/build-packs.sh" --pack base --arch x86_64 --version 0.0.1 \
    --sysroot-dir "${WORK}/sys" --output-dir "$1"
}

build "${WORK}/out1"
touch -d '2030-01-01' "${SYS}/bin/hello"
sleep 2
build "${WORK}/out2"

A="${WORK}/out1/pack-base-0.0.1-x86_64.tar.zst"
B="${WORK}/out2/pack-base-0.0.1-x86_64.tar.zst"
[[ -s "${A}" ]] || { echo "FAIL: first archive missing or empty" >&2; exit 1; }
[[ -s "${B}" ]] || { echo "FAIL: second archive missing or empty" >&2; exit 1; }
HA="$(sha256sum "${A}" | cut -d' ' -f1)"
HB="$(sha256sum "${B}" | cut -d' ' -f1)"
echo "sha256 build1=${HA}"
echo "sha256 build2=${HB}"
[[ ${#HA} -eq 64 && "${HA}" == "${HB}" ]] || { echo "FAIL: archives differ" >&2; exit 1; }
echo "PASS: reproducible archive (${HA})"
