# AndroidCode Runtime Packs

Curated, reproducible Linux userland packs for the AndroidCode `sideload` flavor (`applicationId = dev.androidcode.app.sideload`, `targetSdk = 28`), providing on-device shell, Git, Node.js, and Python toolchains without copying any GPLv3-only `termux-app` code.

---

## 1. The 3 Curated Runtime Packs

| Pack | Purpose | Included Packages |
| --- | --- | --- |
| **`base`** | Core POSIX shell, Git, networking, TLS trust, and shebang rewrite | `bash`, `coreutils`, `diffutils`, `findutils`, `git`, `grep`, `gzip`, `sed`, `tar`, `openssh`, `curl`, `ca-certificates`, `termux-exec` (`libtermux-exec-ld-preload.so`) |
| **`node`** | Web & TypeScript/JavaScript development (Vite, React, Express, Hono) | `nodejs-lts`, `npm`, `pnpm`, native Android `esbuild` (`$PREFIX/bin/esbuild`, exported as `ESBUILD_BINARY_PATH`) |
| **`python`** | Pure Python web services, scripting, and automated testing (FastAPI, Flask) | `python`, `pip`, `pytest`, `ruff` |

Each pack is published for both supported Android ABIs:
- **`arm64-v8a`** (Termux build architecture `aarch64`) — primary physical Android devices
- **`x86_64`** (Termux build architecture `x86_64`) — Android emulators and x86_64 tablets

---

## 2. Immutable Prefix & 16 KB ELF Page Alignment

### Fixed Application Prefix
Every ELF executable and shared library in a Runtime Pack embeds dynamic linker `DT_RUNPATH` / `DT_RPATH`, TLS certificate paths, and compiled-in configuration prefixes. All AndroidCode Runtime Packs are therefore compiled strictly against:

```text
/data/data/dev.androidcode.app.sideload/files/usr
```

- Defined canonically in [termux-packages-overlay/termux_prefix.conf](termux-packages-overlay/termux_prefix.conf).
- `android/app/build.gradle.kts` locks `applicationId = "dev.androidcode.app.sideload"` with **no** `.debug` suffix on the `sideload` flavor so debug and release builds share the exact same prefix.
- `libtermux-exec-ld-preload.so` (installed by `base`) is injected via `LD_PRELOAD` by `LocalPackBackend` so scripts using `#!/usr/bin/env node` or `#!/bin/sh` resolve transparently inside `$PREFIX/bin`.

### Android 15+ 16 KB Page-Size Compliance
Every binary compiled for Runtime Packs passes:

```text
LDFLAGS="-Wl,-z,max-page-size=16384"
```

Before archiving any `.tar.zst`, `packs/scripts/build-packs.sh` scans every ELF file in the staging root with `llvm-readelf -lW` and fails the build if any `PT_LOAD` program header has alignment `< 0x4000` (16384 bytes) or not divisible by `16384`.

---

## 3. Cryptographic Verification (Ed25519 + SHA-256)

`rust/crates/ac-backend/src/pack_installer.rs` verifies every downloaded pack before touching `$PREFIX`:

1. **Exact `PackManifest` JSON Schema**:
   ```json
   {
     "pack_name": "base",
     "version": "1.0.0",
     "abi": "arm64-v8a",
     "sha256": "<64-char lowercase hex SHA-256 of .tar.zst>",
     "ed25519_signature_b64": "<standard Base64 of 64-byte Ed25519 signature>",
     "download_url": "https://github.com/ThinhChauTran263/AndoridCode/releases/download/packs-v1.0.0/pack-base-1.0.0-arm64-v8a.tar.zst",
     "size_bytes": 12345678
   }
   ```
2. **Canonical Signing Payload** (UTF-8 bytes, exact trailing newline):
   ```text
   androidcode-pack-v1\n<pack_name>\n<version>\n<abi>\n<sha256_lowercase>\n
   ```
3. **Atomic & Safe Extraction**:
   - Ed25519 signature is verified against the embedded release verifying key.
   - SHA-256 of the downloaded `.tar.zst` archive is verified against `manifest.sha256`; on mismatch or bad signature, the temporary archive is deleted immediately.
   - Every archive entry is validated against tar-slip path traversal (`..`, absolute paths, Windows prefixes) before unpacking into a clean staging directory.
   - `SYMLINKS.txt` entries (`<target>←<relative_link_path>`) are validated and materialized inside staging before atomic promotion into `$PREFIX`.

---

## 4. Building & Signing Packs

### Packaging & 16 KB Verification (`build-packs.sh`)
```bash
# Package all 3 packs for aarch64 and x86_64 from built .deb artifacts
./packs/scripts/build-packs.sh \
  --pack all \
  --arch all \
  --version 1.0.0 \
  --debs-dir ./packs/cache/debs \
  --output-dir ./packs/output
```

### Signing & Verifying Manifests (`sign-pack.py`)
```bash
# Run built-in cryptographic and end-to-end self-test
python packs/scripts/sign-pack.py --self-test

# Generate an Ed25519 signing keypair (store private key in GitHub Actions secret PACK_SIGNING_KEY_B64)
python packs/scripts/sign-pack.py keygen \
  --private-out /secure/path/pack-signing.key \
  --public-out packs/keys/pack-release.pub

# Sign an archive and produce PackManifest JSON
python packs/scripts/sign-pack.py sign \
  --archive packs/output/pack-base-1.0.0-arm64-v8a.tar.zst \
  --pack-name base \
  --version 1.0.0 \
  --abi arm64-v8a \
  --download-url "https://github.com/ThinhChauTran263/AndoridCode/releases/download/packs-v1.0.0/pack-base-1.0.0-arm64-v8a.tar.zst" \
  --private-key-env PACK_SIGNING_KEY_B64 \
  --output packs/output/pack-base-1.0.0-arm64-v8a.manifest.json

# Verify manifest signature and archive integrity
python packs/scripts/sign-pack.py verify \
  --manifest packs/output/pack-base-1.0.0-arm64-v8a.manifest.json \
  --archive packs/output/pack-base-1.0.0-arm64-v8a.tar.zst \
  --public-key-file packs/keys/pack-release.pub
```

Automated builds run in [`.github/workflows/build-runtime-packs.yml`](../.github/workflows/build-runtime-packs.yml).

---

## 5. GPLv2 / GPLv3 Source Distribution Notice

Some packages inside Runtime Packs (e.g., GNU `bash`, `coreutils`, `git`) are licensed under GPLv2/GPLv3. Complete corresponding sources and build overlays are published with each Runtime Pack release per the Written Offer in [`THIRD-PARTY-NOTICES`](../THIRD-PARTY-NOTICES).
