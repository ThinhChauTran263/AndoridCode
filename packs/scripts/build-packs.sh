#!/usr/bin/env bash
# Reproducible Runtime Pack builder for AndroidCode (base, node, python).
#
# Features:
# - Loads custom sideload prefix (TERMUX_PREFIX from termux_prefix.conf) & package lists
#   from packs/termux-packages-overlay/termux_prefix.conf
# - Supports aarch64 (Android ABI arm64-v8a) and x86_64 (Android ABI x86_64)
# - Converts symlinks into SYMLINKS.txt (target<-link_rel) matching ac-backend PackInstaller
# - Verifies 16 KB ELF LOAD segment alignment (>= 0x4000) with llvm-readelf BEFORE archiving
# - Produces deterministic .tar.zst archives with normalized timestamps and ownership

set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PACKS_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
OVERLAY_CONF="${PACKS_ROOT}/termux-packages-overlay/termux_prefix.conf"

if [[ ! -f "${OVERLAY_CONF}" ]]; then
  echo "ERROR: Missing overlay config: ${OVERLAY_CONF}" >&2
  exit 1
fi

# shellcheck source=../termux-packages-overlay/termux_prefix.conf
source "${OVERLAY_CONF}"

PACK_SELECT="all"
ARCH_SELECT="all"
PACK_VERSION="1.0.0"
DEBS_DIR=""
SYSROOT_DIR=""
OUTPUT_DIR="${PACKS_ROOT}/output"
READELF_BIN="${LLVM_READELF:-}"
VERIFY_ONLY_DIR=""
SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-1704067200}"
ZSTD_LEVEL="${ZSTD_LEVEL:-19}"

usage() {
  cat <<'EOF'
Usage: build-packs.sh [options]

Options:
  --pack <base|node|python|all>   Pack to build (default: all)
  --arch <aarch64|x86_64|all>     Termux target architecture (default: all)
  --version <semver>              Pack version string (default: 1.0.0)
  --debs-dir <dir>                Directory with built .deb packages (expects <dir>/<arch>/*.deb or <dir>/*.deb)
  --sysroot-dir <dir>             Pre-populated prefix tree (expects <dir>/<arch>/<pack> or <dir>/<pack>)
  --output-dir <dir>              Destination for .tar.zst archives (default: packs/output)
  --readelf <path>                Path to llvm-readelf (auto-detected from ANDROID_NDK_HOME or PATH)
  --verify-only <dir>             Only run the 16 KB ELF LOAD alignment check on <dir> and exit
  -h, --help                      Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --pack) PACK_SELECT="$2"; shift 2 ;;
    --arch) ARCH_SELECT="$2"; shift 2 ;;
    --version) PACK_VERSION="$2"; shift 2 ;;
    --debs-dir) DEBS_DIR="$2"; shift 2 ;;
    --sysroot-dir) SYSROOT_DIR="$2"; shift 2 ;;
    --output-dir) OUTPUT_DIR="$2"; shift 2 ;;
    --readelf) READELF_BIN="$2"; shift 2 ;;
    --verify-only) VERIFY_ONLY_DIR="$2"; shift 2 ;;
    -h|--help) usage; exit 0 ;;
    *) echo "ERROR: Unknown option: $1" >&2; usage >&2; exit 2 ;;
  esac
done

detect_readelf() {
  if [[ -n "${READELF_BIN}" && -x "${READELF_BIN}" ]]; then
    echo "${READELF_BIN}"
    return 0
  fi
  if [[ -n "${ANDROID_NDK_HOME:-}" && -d "${ANDROID_NDK_HOME}/toolchains/llvm/prebuilt" ]]; then
    local found
    found="$(find "${ANDROID_NDK_HOME}/toolchains/llvm/prebuilt" -maxdepth 3 -type f -name 'llvm-readelf*' 2>/dev/null | head -n 1 || true)"
    if [[ -n "${found}" && -x "${found}" ]]; then
      echo "${found}"
      return 0
    fi
  fi
  if command -v llvm-readelf >/dev/null 2>&1; then
    command -v llvm-readelf
    return 0
  fi
  if command -v readelf >/dev/null 2>&1; then
    command -v readelf
    return 0
  fi
  echo "ERROR: llvm-readelf (NDK r28+) not found. Pass --readelf or set ANDROID_NDK_HOME." >&2
  return 1
}

is_elf_file() {
  local f="$1"
  local magic
  magic="$(LC_ALL=C head -c 4 "$f" 2>/dev/null | od -An -tx1 | tr -d ' \n' || true)"
  [[ "${magic}" == "7f454c46" ]]
}

verify_16kb_tree() {
  local root_dir="$1"
  local readelf_tool="$2"
  local elf_count=0
  local skipped_rel=0
  local fail_count=0

  while IFS= read -r -d '' file_path; do
    if ! is_elf_file "${file_path}"; then
      continue
    fi

    # Relocatable ELF object files (ET_REL, e.g. python.o / crt*.o) are static build
    # artifacts never mmap'd by Android's dynamic linker and never have PT_LOAD segments.
    local elf_type
    elf_type="$("${readelf_tool}" -h "${file_path}" 2>/dev/null | awk '/^[[:space:]]*Type:[[:space:]]+/ { print $2; exit }' || true)"
    if [[ "${elf_type}" == "REL" ]]; then
      skipped_rel=$((skipped_rel + 1))
      continue
    fi

    elf_count=$((elf_count + 1))

    local load_lines
    if ! load_lines="$("${readelf_tool}" -lW "${file_path}" 2>/dev/null | awk '/^[[:space:]]*LOAD[[:space:]]+/ { print $NF }')"; then
      echo "FAIL [readelf]: ${file_path}" >&2
      fail_count=$((fail_count + 1))
      continue
    fi

    if [[ -z "${load_lines}" ]]; then
      echo "FAIL [no LOAD headers]: ${file_path} (ELF Type=${elf_type:-unknown})" >&2
      fail_count=$((fail_count + 1))
      continue
    fi

    local file_bad=0
    while IFS= read -r align_token; do
      [[ -z "${align_token}" ]] && continue
      local align_val
      if [[ "${align_token}" == 0x* || "${align_token}" == 0X* ]]; then
        align_val=$((align_token))
      else
        align_val=$((16#${align_token}))
      fi
      if (( align_val < 16384 || (align_val % 16384) != 0 )); then
        echo "FAIL [16KB]: ${file_path} has LOAD alignment ${align_token} (${align_val} < 16384)" >&2
        file_bad=1
      fi
    done <<< "${load_lines}"

    if (( file_bad != 0 )); then
      fail_count=$((fail_count + 1))
    fi
  done < <(find "${root_dir}" -type f -print0 | LC_ALL=C sort -z)

  if (( fail_count > 0 )); then
    echo "ERROR: 16 KB ELF alignment verification failed on ${fail_count} of ${elf_count} ELF file(s) in ${root_dir}." >&2
    return 1
  fi

  echo "PASS [16KB]: Verified ${elf_count} ELF binary(ies) under ${root_dir} (all LOAD segments >= 0x4000; skipped ${skipped_rel} ET_REL object file(s))."
}

arch_to_abi() {
  case "$1" in
    aarch64) echo "arm64-v8a" ;;
    x86_64)  echo "x86_64" ;;
    *) echo "ERROR: Unsupported architecture '$1' (expected aarch64 or x86_64)" >&2; return 1 ;;
  esac
}

pack_packages() {
  case "$1" in
    base)   echo "${PACK_BASE_PACKAGES}" ;;
    node)   echo "${PACK_NODE_PACKAGES}" ;;
    python) echo "${PACK_PYTHON_PACKAGES}" ;;
    *) echo "ERROR: Unsupported pack '$1' (expected base, node, or python)" >&2; return 1 ;;
  esac
}

extract_deb() {
  local deb_file="$1"
  local dest_dir="$2"
  if command -v dpkg-deb >/dev/null 2>&1; then
    dpkg-deb -x "${deb_file}" "${dest_dir}"
  else
    local tmp_ar
    tmp_ar="$(mktemp -d)"
    (cd "${tmp_ar}" && ar x "${deb_file}")
    local data_tar
    data_tar="$(find "${tmp_ar}" -maxdepth 1 -name 'data.tar.*' | head -n 1)"
    if [[ -z "${data_tar}" ]]; then
      rm -rf "${tmp_ar}"
      echo "ERROR: No data.tar.* found in ${deb_file}" >&2
      return 1
    fi
    tar -xf "${data_tar}" -C "${dest_dir}"
    rm -rf "${tmp_ar}"
  fi
}

generate_symlinks_manifest() {
  local stage_root="$1"
  local manifest_file="${stage_root}/SYMLINKS.txt"
  : > "${manifest_file}"

  # PackInstaller expects: <target>←<relative_link_path>
  local arrow
  arrow="$(printf '\xe2\x86\x90')"

  while IFS= read -r -d '' link_path; do
    local target rel_link
    target="$(readlink "${link_path}")"
    rel_link="${link_path#"${stage_root}/"}"
    printf '%s%s%s\n' "${target}" "${arrow}" "${rel_link}" >> "${manifest_file}"
    rm -f "${link_path}"
  done < <(find "${stage_root}" -type l -print0 | LC_ALL=C sort -z)

  if [[ ! -s "${manifest_file}" ]]; then
    rm -f "${manifest_file}"
  fi
}

build_single_pack() {
  local pack_name="$1"
  local arch="$2"
  local readelf_tool="$3"
  local abi
  abi="$(arch_to_abi "${arch}")"

  local work_dir
  work_dir="$(mktemp -d)"
  trap 'rm -rf "${work_dir}"' RETURN

  local extract_root="${work_dir}/raw"
  local stage_root="${work_dir}/stage"
  mkdir -p "${extract_root}" "${stage_root}"

  if [[ -n "${SYSROOT_DIR}" ]]; then
    local src_tree=""
    if [[ -d "${SYSROOT_DIR}/${arch}/${pack_name}" ]]; then
      src_tree="${SYSROOT_DIR}/${arch}/${pack_name}"
    elif [[ -d "${SYSROOT_DIR}/${abi}/${pack_name}" ]]; then
      src_tree="${SYSROOT_DIR}/${abi}/${pack_name}"
    elif [[ -d "${SYSROOT_DIR}/${pack_name}" ]]; then
      src_tree="${SYSROOT_DIR}/${pack_name}"
    else
      echo "ERROR: Sysroot directory not found for pack=${pack_name} arch=${arch} under ${SYSROOT_DIR}" >&2
      return 1
    fi
    cp -a "${src_tree}/." "${stage_root}/"
  elif [[ -n "${DEBS_DIR}" ]]; then
    local pkg_list deb_search_dir
    pkg_list="$(pack_packages "${pack_name}")"
    if [[ -d "${DEBS_DIR}/${arch}" ]]; then
      deb_search_dir="${DEBS_DIR}/${arch}"
    else
      deb_search_dir="${DEBS_DIR}"
    fi

    local matched_count=0
    local -a resolved_debs=()
    if command -v dpkg-deb >/dev/null 2>&1 && command -v python3 >/dev/null 2>&1; then
      local resolved_list
      if ! resolved_list="$(python3 - "${deb_search_dir}" "${arch}" "${pkg_list}" <<'PY'
import glob, os, re, subprocess, sys
from collections import deque

deb_dir, arch, seed_str = sys.argv[1], sys.argv[2], sys.argv[3]
seeds = [p for p in seed_str.split() if p]

# Index available .debs for target arch or arch-independent ("all")
by_pkg = {}
provides_map = {}
deps_map = {}

all_debs = []
for root, _, files in os.walk(deb_dir):
    for fn in sorted(files):
        if fn.endswith(f"_{arch}.deb") or fn.endswith("_all.deb"):
            all_debs.append(os.path.join(root, fn))

for path in sorted(all_debs):
    try:
        out = subprocess.check_output(
            ["dpkg-deb", "-f", path, "Package", "Depends", "Provides"],
            text=True,
            stderr=subprocess.DEVNULL,
        )
    except Exception:
        continue
    pkg = ""
    depends = ""
    provides = ""
    for line in out.splitlines():
        if line.startswith("Package:"):
            pkg = line.split(":", 1)[1].strip()
        elif line.startswith("Depends:"):
            depends = line.split(":", 1)[1].strip()
        elif line.startswith("Provides:"):
            provides = line.split(":", 1)[1].strip()
    if not pkg:
        continue
    by_pkg[pkg] = path
    deps_map[pkg] = depends
    if provides:
        for item in provides.split(","):
            pname = re.sub(r"\s*\(.*?\)", "", item).strip()
            if pname and pname not in provides_map:
                provides_map[pname] = pkg

def resolve_pkg_name(name: str):
    if name in by_pkg:
        return name
    if name in provides_map and provides_map[name] in by_pkg:
        return provides_map[name]
    return None

missing = [s for s in seeds if resolve_pkg_name(s) is None]
if missing:
    sys.stderr.write(f"ERROR: Missing .deb for package(s) {missing} (arch={arch}) in {deb_dir}\n")
    sys.exit(1)

visited = set()
queue = deque()
for s in seeds:
    r = resolve_pkg_name(s)
    if r and r not in visited:
        visited.add(r)
        queue.append(r)

while queue:
    cur = queue.popleft()
    dep_raw = deps_map.get(cur, "")
    if not dep_raw:
        continue
    for group in dep_raw.split(","):
        alts = [re.sub(r"\s*\(.*?\)", "", a).split(":")[0].strip() for a in group.split("|")]
        alts = [a for a in alts if a]
        if not alts:
            continue
        # Prefer already-selected alternative, else first available in deb_dir
        chosen = next((resolve_pkg_name(a) for a in alts if resolve_pkg_name(a) in visited), None)
        if chosen is None:
            chosen = next((resolve_pkg_name(a) for a in alts if resolve_pkg_name(a) is not None), None)
        if chosen and chosen not in visited:
            visited.add(chosen)
            queue.append(chosen)

for pkg in sorted(visited):
    print(by_pkg[pkg])
PY
      )"; then
        return 1
      fi
      while IFS= read -r deb_path; do
        [[ -z "${deb_path}" ]] && continue
        resolved_debs+=("${deb_path}")
      done <<< "${resolved_list}"
    else
      for pkg in ${pkg_list}; do
        local deb_path
        deb_path="$(find "${deb_search_dir}" -maxdepth 2 -type f \( -name "${pkg}_*_${arch}.deb" -o -name "${pkg}_*_all.deb" \) | LC_ALL=C sort | tail -n 1 || true)"
        if [[ -z "${deb_path}" ]]; then
          echo "ERROR: Missing .deb for package '${pkg}' (arch=${arch}) in ${deb_search_dir}" >&2
          return 1
        fi
        resolved_debs+=("${deb_path}")
      done
    fi

    for deb_path in "${resolved_debs[@]}"; do
      echo "  [extract] $(basename "${deb_path}")"
      extract_deb "${deb_path}" "${extract_root}"
      matched_count=$((matched_count + 1))
    done

    if (( matched_count == 0 )); then
      echo "ERROR: No .deb packages extracted for pack=${pack_name} arch=${arch}" >&2
      return 1
    fi

    local prefix_extracted="${extract_root}/${ANDROIDCODE_PREFIX_REL}"
    if [[ ! -d "${prefix_extracted}" ]]; then
      echo "ERROR: Expected custom prefix '${ANDROIDCODE_PREFIX_REL}' not found inside extracted .deb files." >&2
      echo "       Rebuild packages with TERMUX_PREFIX=${TERMUX_PREFIX} and LDFLAGS='${LDFLAGS}'." >&2
      return 1
    fi
    cp -a "${prefix_extracted}/." "${stage_root}/"
  else
    echo "ERROR: Provide either --debs-dir <dir> or --sysroot-dir <dir>." >&2
    return 1
  fi

  # Strip metadata-only docs/manpages to keep mobile download size lean
  rm -rf "${stage_root}/share/man" "${stage_root}/share/doc" "${stage_root}/share/info"

  # Mandatory 16 KB ELF LOAD alignment gate BEFORE archiving
  verify_16kb_tree "${stage_root}" "${readelf_tool}"

  # Record symlinks in SYMLINKS.txt matching PackInstaller::apply_symlinks_manifest
  generate_symlinks_manifest "${stage_root}"

  mkdir -p "${OUTPUT_DIR}"
  local out_archive="${OUTPUT_DIR}/pack-${pack_name}-${PACK_VERSION}-${abi}.tar.zst"
  local tmp_tar="${work_dir}/pack.tar"

  if tar --version 2>/dev/null | grep -qi 'GNU tar'; then
    tar --sort=name \
      --mtime="@${SOURCE_DATE_EPOCH}" \
      --owner=0 --group=0 --numeric-owner \
      -C "${stage_root}" \
      -cf "${tmp_tar}" .
  else
    tar -C "${stage_root}" -cf "${tmp_tar}" .
  fi

  if ! command -v zstd >/dev/null 2>&1; then
    echo "ERROR: zstd is required to compress Runtime Pack archives." >&2
    return 1
  fi

  zstd -f -"${ZSTD_LEVEL}" --threads=0 -o "${out_archive}" "${tmp_tar}"

  local sha_val size_val
  if command -v sha256sum >/dev/null 2>&1; then
    sha_val="$(sha256sum "${out_archive}" | awk '{print $1}')"
  else
    sha_val="$(shasum -a 256 "${out_archive}" | awk '{print $1}')"
  fi
  size_val="$(wc -c < "${out_archive}" | tr -d ' ')"

  echo "BUILT: ${out_archive} (size=${size_val} bytes, sha256=${sha_val})"
}

READELF_TOOL="$(detect_readelf)"

if [[ -n "${VERIFY_ONLY_DIR}" ]]; then
  verify_16kb_tree "${VERIFY_ONLY_DIR}" "${READELF_TOOL}"
  exit 0
fi

declare -a PACKS=()
if [[ "${PACK_SELECT}" == "all" ]]; then
  PACKS=(base node python)
else
  PACKS=("${PACK_SELECT}")
fi

declare -a ARCHS=()
if [[ "${ARCH_SELECT}" == "all" ]]; then
  ARCHS=(aarch64 x86_64)
else
  ARCHS=("${ARCH_SELECT}")
fi

echo "AndroidCode Runtime Pack Builder"
echo "  Prefix  : ${TERMUX_PREFIX}"
echo "  LDFLAGS : ${LDFLAGS}"
echo "  Version : ${PACK_VERSION}"
echo "  Readelf : ${READELF_TOOL}"

for arch in "${ARCHS[@]}"; do
  for pack in "${PACKS[@]}"; do
    echo "==> Packaging pack=${pack} arch=${arch} ($(arch_to_abi "${arch}"))"
    build_single_pack "${pack}" "${arch}" "${READELF_TOOL}"
  done
done
