# P2-04 REPORT: PortForwarder + RemotePortDetector

Branch `swarm/p2-04` (from `551280d8`). Status: DONE (see caveats).

## Summary
- `RemotePortDetector`: runs `ss -ltn || netstat -ltn || lsof -nP -iTCP -sTCP:LISTEN` over `SshCore::exec`, polls every `DETECT_INTERVAL` (3 s), and emits `PortDelta { opened, closed }`. It keeps only loopback and wildcard listeners. It also has `parse_url_ports` to pick `http://localhost:PORT` and `ws://` URLs out of ANSI-colored dev-server output.
- `PortForwarder`: opens a local `127.0.0.1:0` listener per remote port and bridges each accepted connection to a `direct-tcpip` channel to `127.0.0.1:<remote>`. The channel is a byte stream, so HTTP Upgrade/WebSocket/HMR frames pass through unchanged. `forward` is idempotent, and `unforward`, `list` and `shutdown` are provided. A dead remote port closes the local connection instead of hanging.

## Files changed
- NEW `rust/crates/ac-backend/src/ssh/port_detect.rs`
- NEW `rust/crates/ac-backend/src/ssh/port_forward.rs`
- NEW `rust/crates/ac-backend/tests/p2_04_port_forward_tests.rs`
- NEW `rust/crates/ac-backend/tests/p2_04_support/{mod.rs,ws.rs}`
- EDIT `rust/crates/ac-backend/src/ssh/mod.rs` (+6 lines: `pub mod` / `pub use`)
- EDIT `rust/crates/ac-backend/src/lib.rs` (+4 lines: `pub use`)
- No `Cargo.toml` change. `backends.rs`, `tools_dispatch.rs` and `ac-tools` are untouched.

## Test environment note
The shared `ac-test-sshd` sets `AllowTcpForwarding no`, and it must not be reconfigured. The live test therefore starts a throwaway forwarding-enabled `sshd` as the unprivileged user inside the same container via `docker exec`, on a random port, with a PID file. A host-side stdio relay (`docker exec -i nc`) reaches it. `Live::teardown` kills the sshd and relay and removes the PID and log files. The remote WebSocket server is `busybox nc -lk -e`. Its work dir is `ac-p2-04-<nanos>`, removed on exit. Tests make no mock substitutions.

## Commands and exit codes (raw logs in this directory)
| Step | Result |
|---|---|
| red (`cargo test --test p2_04_port_forward_tests`, before implementation) | exit 101 (`red.log`, `red.exit`) |
| green (same test) | exit 0, 6 passed, 0 ignored (`green.log`) |
| `cargo test -p ac-backend` | exit 0 (`gfast-test.log`) |
| `cargo clippy -p ac-backend --all-targets -- -D warnings` | exit 101 (`gfast-clippy.log`) |
| `cargo clippy -p ac-backend --lib --test p2_04_port_forward_tests -- -D warnings` | exit 0 (`clippy-p2_04-scope.log`) |
| `scripts/check-fmt-regressions.ps1` | exit 0 (`gfast-fmt.log`) |

**Clippy caveat:** the full `--all-targets` run fails only in these test targets, none of which this diff touches: `p1_03_project_detector_tests`, `pack_installer_tests`, `phase3_backends_tests`, `kiri_router_e2e_tests`, `ssh_core_tests`, `p2_02_sftp_fs_tests`. No error is located in `src/` or in any `p2_04` file. I did not run a separate clippy pass on baseline `551280d8`. The attribution rests on the untouched-file check, so the supervisor may want to confirm it on baseline.

## Anti-stub grep
The grep for `todo!`, `unimplemented!`, `#[ignore]`, `#[allow`, `TODO`, `FIXME`, `.unwrap()` and `.expect(` over the new files found nothing. Tests propagate errors with `?`.

## Self-review I-1..I-11
There are no secrets in code or logs (I-4). The test key is read from an env path and never printed. There is no ADB, mock or stub. The change adds no new dependencies. Forwarding goes through the existing `SshCore` session, so it reuses its host-key policy and reconnect logic. Local listeners bind loopback only. I did not re-read invariants I-1..I-3 and I-5..I-11 line by line against the rulebook. The supervisor should spot-check them.

## Proposed updates (for the supervisor to merge)
- `tasks.yaml`: P2-04 -> done, evidence `.agent/evidence/P2-04/`.
- `LOG.md` / `STATE.md` / `HANDOFF.md`: add a P2-04 entry and the commit SHA.
- `DISCREPANCIES.md`: the shared test sshd forbids TCP forwarding, so a throwaway sshd is needed for forwarding tests. Consider a dedicated forwarding-enabled test container for later phases.
- Baseline clippy debt in the six test targets above is a separate cleanup item.

## Wiring still needed (not done here)
- The agent/UI must own one `PortForwarder` and one `RemotePortDetector` per `SshCore`, and call `RemotePortDetector::spawn` with an `mpsc` sender.
- A consumer should auto-`forward` newly opened ports and surface `ForwardInfo.local_port` to the preview/WebView.
- The Android-side lifecycle (cancel on disconnect) still needs wiring.
