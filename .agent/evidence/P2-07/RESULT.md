# P2-07 OciPuller (Tier 2A, pure Rust) - RESULT

Flag: EMULATOR_ACCEPTED (human decision T2A = GO CO DIEU KIEN).

## Done
- rust/crates/ac-backend/src/oci/mod.rs: OciPuller (index -> linux/arm64/v8, config + layers), OciLayout, blob cache blobs/
  (streaming SHA-256 64KiB, .part resume via Range, bad blob never enters cache), staging -> rename (failed pull leaves nothing),
  image-config.json (Env/WorkingDir/Cmd/User, never executes ENTRYPOINT/CMD), gc_blobs, digest format guard.
- oci/layer.rs: apply_layer - gzip/zstd/plain, .wh.<name>, .wh..wh..opq (shields entries created in the same layer),
  hard link -> copy, device/FIFO skipped, setuid/setgid dropped, owner rwx/rw forced, PathTraversal on abs/.. names and link
  targets, writes never follow a symlink planted by a lower layer.
- oci/http.rs: HttpRegistry (reqwest rustls): anonymous bearer token from WWW-Authenticate, Range resume, 429 -> clear error.
- ac-backend/Cargo.toml: + flate2, reqwest (both already in workspace); lib.rs: pub mod oci; Cargo.lock updated.

## Gates (exit codes)
- RED before impl: red-before-impl.log (exit 101); GREEN host Windows: 12/12 (exit 0)
- cargo fmt --check 0; clippy -p ac-backend --lib -D warnings 0; clippy p2_07 test target -D warnings 0; cargo test -p ac-backend 0
- cargo check --target aarch64-linux-android (lib + p2_07 test) 0 (compiles the cfg(unix) branches)
- emulator-5554 (API 35, x86_64, page 4KB): p2_07 test binary built for x86_64-linux-android, 14/14 PASS incl. setuid + symlink-escape, exit 0
- check-invariants 0; check-anti-fake 0; check-play-compliance 0

## Risks / NOT done
- HttpRegistry has no live or loopback test (compile + clippy only). No real Docker Hub pull of debian:trixie-slim was run.
  Layer application is tested with synthetic tar layers, not a real Debian rootfs.
- arm64 on a real 16KB device NOT tried (EMULATOR_ACCEPTED); emulator is x86_64 4KB.
- Non-UTF-8 entry names are rejected (Layer error); symlink entries are skipped on the Windows dev host only.
- Not wired into ProotLinuxBackend setup flow (out of P2-07 DoD).
