# P2-05 - UI Hosts + probe nang luc (REPORT)

Nhanh `swarm/p2-05` (tach tu `swarm/p2-04` @ 174acbdf). Bao cao bang tieng Viet khong dau de tranh loi ma hoa tren Windows.

## 1. Tom tat

DoD: `hosts.toml` khong chua secret, probe 1 lenh ra `Capabilities`, man hinh Settings -> Hosts (fingerprint TOFU, test connection, copy public key).

- `ac-backend::hosts` (module moi): `config.rs` (`HostsConfigStore`, `HostsFile`, `HostConfig`, `HostsPaths`), `probe.rs` (`probe_command`, `parse_probe_output`, `ProbeReport::capabilities`), `mod.rs` (`check_host_key`, `test_host_connection`, `host_public_key`, `build_connect_config`).
- `hosts.toml` tai `files/config/hosts.toml`, chi giu `key_ref = "keystore:ssh/<id>"`, co `jump` (ProxyJump, phat hien vong lap). Gia tri co dang secret (PRIVATE KEY, BEGIN, ...) bi tu choi khi validate.
- Probe: dung MOT lenh `sh -c '<script>'` qua `SshCore::exec`, POSIX sh, khong dung bashism. Parse ra `Capabilities`: NATIVE_SPEED luon co, NODE, PYTHON, GLIBC, APT, DOCKER (can docker server tra loi), GPU (nvidia-smi), PERSISTENT_PTY (tmux). `complete` chi true khi thay sentinel `probe_done=1`.
- TOFU: `check_host_key` doc fingerprint `SHA256:` that tu server, tra `unknown | matched | mismatch`. `hosts.trustHostKey` chi pin khi fingerprint nguoi dung thay trung voi fingerprint server dang trinh bay luc do, va tu choi ngay khi state la `mismatch`.
- I-8: khong co RPC nao ghi de pin da co. `HostKeyMismatch` -> ma `HOST_KEY_MISMATCH`, ca `trustHostKey` lan `test` deu bi chan (co test).
- Daemon: file moi `ac-daemon/src/hosts_rpc.rs`, them 1 dong `pub mod` va 1 arm `m if m.starts_with("hosts.")` trong `zcode_bridge_adapter.rs`. Cac method: `hosts.list/save/remove/checkHostKey/trustHostKey/test/publicKey/generateKey`.
- UI: file moi `web-ui/apps/android-shell/src/extensions/HostsTab.tsx`, them tab "Hosts" vao `AndroidCodeExtensionsPanel.tsx` (4 sua nho: import, type `ExtensionTabId`, muc tab, render).

## 2. File doi

Sua (nho):
- `rust/crates/ac-backend/src/lib.rs` (+`pub mod hosts`, +`pub use hosts::{...}`)
- `rust/crates/ac-daemon/src/lib.rs` (+`pub mod hosts_rpc`)
- `rust/crates/ac-daemon/src/zcode_bridge_adapter.rs` (+1 dong dispatch `hosts.`)
- `web-ui/apps/android-shell/src/extensions/AndroidCodeExtensionsPanel.tsx` (+tab Hosts)

Moi:
- `rust/crates/ac-backend/src/hosts/{mod.rs,config.rs,probe.rs}`
- `rust/crates/ac-backend/tests/p2_05_hosts_probe_tests.rs` (6 test)
- `rust/crates/ac-daemon/src/hosts_rpc.rs`
- `rust/crates/ac-daemon/tests/p2_05_hosts_rpc_tests.rs` (2 test)
- `web-ui/apps/android-shell/src/extensions/HostsTab.tsx`
- `.agent/evidence/P2-05/*`

Khong dung: `ac-agent/src/tools_dispatch.rs`, `ac-agent/src/lib.rs`, `ac-tools/`, `ac-backend/src/backends.rs`, `.agent/*.md`, `.agent/tasks.yaml`.

## 3. Lenh va exit code (lay tu file `.exit` that)

| Buoc | Lenh | Exit | Ghi chu |
|---|---|---|---|
| Red | `cargo test -p ac-backend --test p2_05_hosts_probe_tests` (truoc khi code) | 101 | `red.log`: E0432 unresolved imports `build_connect_config`, `check_host_key`, `parse_probe_output`, `probe_command`... |
| Green (probe) | cung lenh, sau khi code | 0 | `green.log`: 6/6 ok, gom `live_probe_one_command_matches_independent_checks` va `live_host_key_mismatch_is_hard_blocked` chay tren Docker sshd that 127.0.0.1:22229 |
| Green (daemon RPC) | `cargo test -p ac-daemon --test p2_05_hosts_rpc_tests` | 0 | `daemon-green.log`: 2/2 ok (full flow save -> check -> trust -> test -> publicKey -> generateKey -> remove; changed key bi chan cung) |
| Full backend | `cargo test -p ac-backend` | 0 | `gfast-test.log`: moi binary test ok, 0 failed, 0 ignored |
| Clippy (lib + test cua P2-05) | `cargo clippy -p ac-backend -p ac-daemon --lib --test p2_05_hosts_probe_tests --test p2_05_hosts_rpc_tests` | 0 | `final-clippy.log`: 0 `error`, khong co canh bao tro toi `hosts/`, `hosts_rpc`, `p2_05` |
| Clippy (toan bo target ac-backend) | `gfast-clippy.log` | 101 | Loi nam o 6 file test co san: `p1_03_project_detector_tests`, `pack_installer_tests`, `phase3_backends_tests`, `ssh_core_tests`, `kiri_router_e2e_tests`, `p2_02_sftp_fs_tests` (unwrap/expect/deprecated). Khong file nao trong so do bi diff nay chung toi. Khong co loi moi |
| Fmt | `rustfmt --edition 2021 <file moi>` | 0 | chi cac file moi cua P2-05 |
| Fmt gate | `scripts/check-fmt-regressions.ps1` | 0 | PASS: 0 new drift (72 checked, 2 pre-existing) |
| Web install | `pnpm install --frozen-lockfile` | 0 | |
| Web typecheck | `pnpm typecheck` | 2 | 116 loi TS co san o `packages/ui`, `packages/rpc` (COMMANDS.md da ghi baseline). 0 loi trong `HostsTab.tsx` / `AndroidCodeExtensionsPanel.tsx` |
| Web build | `pnpm build` | 0 | `web-build.log` da cat con phan duoi |
| Chong stub | grep `todo!|unimplemented!|#[ignore]|#[allow(clippy|unwrap()|expect(|TODO|FIXME` tren file moi | khong co ket qua | |
| Chong secret | grep `BEGIN ... PRIVATE`, `id_ed25519` trong `hosts/`, `hosts_rpc.rs`, evidence | khong co ket qua | |

Do o D: day (100%) nen `cargo` tran o dia o lan chay dau (`No space left on device`, log cu da bi ghi de). Da xoa `rust/target` cua CHINH worktree nay va build vao `CARGO_TARGET_DIR=C:/Users/User/.cache/ac-target-swarm-p2-05`. Khong dong vao target cua worktree khac.

## 4. Tu ra soat bat bien

- I-4 (khong secret): `hosts.toml` chi co `key_ref`; `HostConfig::validate` tu choi noi dung giong secret; RPC chi tra nua PUBLIC cua key (test khang dinh khong co `PRIVATE`); log/evidence khong chua key. Master secret cua keystore doc tu `SecretStore` (`ssh:master`), khong ghi ra dia.
- I-8 (HostKeyMismatch chan cung): co test tren sshd that, ca `trustHostKey` va `test` deu loi `HOST_KEY_MISMATCH`, pin cu khong bi doi. UI hien canh bao va vo hieu hoa nut Test, khong co nut cho phep chap nhan khoa moi.
- Cac bat bien khac (I-1..I-3, I-5..I-7, I-9..I-11): khong thay doi duong chay lien quan, khong cham agent loop, tools dispatch, backends, sandbox. Khong dung ADB. Test dung `Result` + `?`, khong unwrap/expect, khong them `#[ignore]` hay `#[allow(clippy...)]`.
- Luat chong lam gia: test tich hop chay tren Docker sshd that; test probe so khop ket qua cua lenh doc lap tren host that, khong mock.

## 5. De xuat cho supervisor

- `tasks.yaml`: dat P2-05 `done` cho phan Rust (hosts.toml, probe, TOFU, RPC). Phan UI: `partial` (xem muc 6) cho toi khi co kiem tra tren man hinh that.
- DECISIONS: ghi (a) RPC cua Settings -> Hosts nam trong kenh `androidcode-extensions` voi tien to `hosts.`; (b) master secret cua keystore SSH day vao `SecretStore` voi ref `ssh:master`; (c) `trustHostKey` bat buoc truyen lai fingerprint da hien thi (chong TOCTOU) va khong bao gio ghi de pin; (d) khi D: day, dung `CARGO_TARGET_DIR` tren C:.
- LOG: P2-05 commit tren `swarm/p2-05`, evidence o `.agent/evidence/P2-05/`.

## 6. Con thieu (khong gia)

1. Android Kotlin CHUA day master secret vao `SecretStore` voi ref `ssh:master`. Khi chua co, moi `hosts.*` can keystore tra `SETUP_REQUIRED` (loi ro rang, khong crash). Test dua secret vao bang `daemon.put_secret`. Can mot task Android rieng noi Android Keystore -> daemon.
2. UI `HostsTab.tsx` moi qua typecheck (0 loi trong file) va build; android-shell khong co khung vitest nen khong co unit test UI, va chua chup/chay tren man hinh that hay thiet bi. Chua kiem tra giao dien bang mat.
3. `hosts.test` hien tai chi ket noi truc tiep toi host; chuoi ProxyJump duoc phan giai/kiem tra vong lap trong config nhung chua duoc dung de di qua jump host tren kenh that (can SshCore ho tro jump, ngoai pham vi).
4. Test daemon RPC khong co lan chay red rieng (duoc viet cung luc voi `hosts_rpc.rs`); test probe o `ac-backend` co red that (muc 3).
5. Chua chay clippy baseline 174acbdf lai de so; ket luan "0 loi moi" dua tren viec tap loi chi nam trong 6 file test khong bi sua va `final-clippy` sach tren moi file do P2-05 them.

## 7. Kiem tra UI tren emulator-5554 (C7, bo sung)

Test instrumentation `android/app/src/androidTest/java/dev/androidcode/app/ui/HostsSettingsUiTest.kt` (+ `WebShellTestSupport.kt`) dieu khien WebView that cua man Settings -> Hosts tren emulator-5554 (AVD androidcode_api35, Android 15), flavor sideload. sshd that: container rieng `ac-ui-sshd` (image lscr.io/linuxserver/openssh-server, 127.0.0.1:22241 -> emulator thay qua 10.0.2.2:22241; cong 22231 da bi `ac-p3-01-gw` chiem nen doi sang 22241). Khoa tam nam trong `.agent/tmp/ui-sshd/` (bi .gitignore, khong commit).

Luong test: them host -> check host key (TOFU prompt) -> trust (pin SHA256) -> Test connection (Connected, Linux x86_64) -> Public key + Copy -> doi host key cua sshd (rotate) -> Check/Test bi chan cung HOST_KEY_MISMATCH, nut Test bi vo hieu hoa, khong co nut chap nhan khoa moi, pin cu giu nguyen -> remove host.

| Lan | Log | Ket qua |
|---|---|---|
| run1 | `raw/ui-hosts-run1.log` | DO o buoc 7 (rotate): loi harness, image linuxserver khong tu sinh lai host key khi xoa thu muc; khong phai loi san pham |
| run2 | `raw/ui-hosts-run2.log` | DO: loi quote trong lenh rotate cua watcher |
| run3 | `raw/ui-hosts-run3.log` | EXIT_CODE=0, `BUILD SUCCESSFUL`, 1 test 0 failed |

XML ket qua that: `raw/result-xml-run3/TEST-androidcode_api35(AVD) - 15-_app-sideload.xml` (tests=1 failures=0 errors=0 skipped=0, testcase `addProbeTofuTestConnectionAndHostKeyMismatchBlock`). Logcat marker `UI_HOSTS` o `raw/result-xml-run3/.../logcat-*.txt`.

Anh chup bang `adb -s emulator-5554 exec-out screencap -p` (trong `screens/`): `p2-05-hosts-empty.png`, `-setup-required.png`, `-added.png`, `-tofu-prompt.png`, `-pinned.png`, `-test-connection.png`, `-public-key.png`, `-key-mismatch-blocked.png`. Anh mismatch hien canh bao cam 'Host key changed. Pinned SHA256:... server presents SHA256:... Connection blocked.' va pin cu van hien.

Don dep: watcher host-side dung lai; `ac-ui-sshd` dang chay den het cac task UI roi se go (xem REPORT cuoi). Khong dung container ac-test-sshd, mtf-*, schoolerp360_*. ADB chi dung -s emulator-5554. Quet secret tren evidence P2-05: khong co khoa rieng/mat khau.

Co con lai: dau 'rotate' trong logcat chi la marker cua watcher; viec doi key thuc su do watcher chay docker exec (xem `ui-hosts-watcher.ps1`). Dau vet `CopyPublicKey` vao clipboard Android chua duoc xac minh bang doc clipboard (UNVERIFIED), chi xac minh nut hien thi va public key hien trong anh.
