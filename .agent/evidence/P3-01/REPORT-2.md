# P3-01 REPORT-2 - Docker engine THAT + bo kiri khoi ContainerRuntime (D-021 C7, C8)

Nhanh: `swarm/p301` (worktree `.worktrees/swarm-p301`, tach tu `runtime-4-tier` @ abd87250). Commit SHA: xem cuoi cau tra loi cua agent (commit nay chua the tu tham chieu SHA cua chinh no).
PASS/FAIL lay tu exit code; log tho nam trong thu muc nay (`.agent/evidence/P3-01/`).

## 1. Da lam

1. **Test tich hop Docker engine THAT** (`rust/crates/ac-backend/tests/p3_01_docker_engine_tests.rs` + `tests/p3_01_docker_support/mod.rs`). Khong mock: `ContainerHost` chay `docker pull/run/exec/rm/inspect` that qua SSH toi gateway `ac-p3-01-gw` (container co tien to `ac-p3-01-`), gateway noi toi Docker Desktop 29.x tren host. Image `alpine@sha256:d9e853e87e55526f6b2917df91a2115c36dd7c696a35be12163d44e6e2a4b6bc` (pin theo digest, xac minh tu output pull/inspect - I-7, xem `docker-pull-alpine.log`, `docker-inspect-alpine.log`).
2. 6 test, tat ca PASS (`docker-live.log`, exit `docker-live.exit` = 0, `6 passed; 0 failed; 0 ignored`):
   - `docker_required_flag_fails_when_docker_env_is_missing` (logic thuan, luon chay).
   - `live_probe_finds_the_real_docker_engine` (docker client 29.10.1).
   - `live_pull_enforces_the_digest_policy_i7`: pull theo digest -> `digest_verified`; tag mutable bi tu choi `container.image_digest_required`; opt-in `AllowMutableTag` duoc bao la KHONG verified; digest gia bi engine tu choi `container.command_failed`.
   - `live_container_runs_from_spec_with_workspace_only_mounts`: id 64 hex; exit code/stdout/stderr dung (`exit 7`, `out\n`, `err\n`); ghi qua mount container->host va host->container; mount `ro` doc duoc, ghi bi `Read-only`, file khong xuat hien tren host; `--network none` khong co NIC that va bang route rong; `docker inspect` cho thay DUNG 3 bind mount khai bao (workspace + data(ro) + shared), `Privileged=false`, khong CapAdd/Devices/SecurityOpt, khong PidMode/Userns host, `NanoCpus`/`Memory` dung, nhan `androidcode.managed=1`.
   - `live_resource_limits_and_loopback_only_ports`: cong chi bind `127.0.0.1`, mang mac dinh co `eth0`.
   - `live_exec_failures_are_reported_not_hidden`: exit 0/1/3/255 dung; binary khong ton tai -> 126/127 + `not found`; container khong ton tai -> exit != 0 + `No such container`; `remove` ten khong ton tai idempotent (da xac minh `docker rm -f` exit 0 tren engine that); ten bi validator chan (`bad name; rm -rf /`) -> `container.invalid_spec`, khong cham engine.
3. **Cong ANDROIDCODE_TEST_DOCKER_REQUIRED=1** (mau nhu ANDROIDCODE_TEST_SSH_REQUIRED): khi dat co ma thieu `ANDROIDCODE_TEST_DOCKER_SSH_PORT` thi cac test live **FAIL** (khong am tham skip). Bang chung: `docker-required-nocfg.log` (exit 101, `Error: "ANDROIDCODE_TEST_DOCKER_REQUIRED is set but ANDROIDCODE_TEST_DOCKER_SSH_PORT is missing"`, 5 test live FAILED). Khong dat co thi test tu bo qua kem thong bao SKIPPED.
4. **shell_escape / tu choi co ma**: test thuan trong `p3_01_container_runtime_tests.rs` (8 test, `green2-container.log` exit 0): lenh run/pull/exec/rm duoc shell-escape voi dau vao doc hai; `spec_validation_rejects_unsafe_fields` (mount ngoai workspace, `..`, privileged-like field, ten xau); `none_is_refused_and_never_preferred`; harness SSH cu khong co docker -> loi co ma, khong gia lap thanh cong (`live_container_commands_are_refused_with_codes_never_faked`).
5. **C8 - bo kiri khoi runtime container** (test do truoc: `red2-kiri.log` exit 101, `kiri_is_not_a_v1_runtime_c8` FAILED; sau sua: `green2-container.log` exit 0). Da go `Kiri` khoi `ContainerRuntime`, khoi command builder/host/probe va khoi ma loi. Ten `kiri`/`Kiri`/`KIRI` khong con round-trip qua kieu serialize cua runtime. Sua o `src/container/{mod,command,host}.rs`, `src/hosts/config.rs`.
6. Don container: chi dong ten `ac-p3-01-`. Cuoi cung chi con `ac-p3-01-gw` (gateway, `docker ps -a --filter name=ac-p3-01-`). Hai container test `ac-p3-01-...-exec/-life` do lan panic truoc de lai da duoc go thu cong (chi tien to `ac-p3-01-`). Khong dung `ac-test-sshd`, `mtf-*`, `schoolerp360_*`.

## 2. Lenh va exit code

| Lenh | Exit | Log |
|---|---|---|
| `cargo test -j 2 -p ac-backend --test p3_01_docker_engine_tests -- --nocapture --test-threads=1` (REQUIRED=1, day du cau hinh) | 0 | `docker-live.log`, `docker-live.exit` |
| cung lenh, REQUIRED=1 nhung thieu `..._DOCKER_SSH_PORT` | 101 (mong doi: FAIL) | `docker-required-nocfg.log` |
| `cargo test -p ac-backend --test p3_01_container_runtime_tests` (sau go kiri) | 0 | `green2-container.log` |
| red cua C8 (truoc khi go kiri) | 101 (mong doi: do) | `red2-kiri.log` |
| `cargo fmt -p ac-backend -- --check` (sau `cargo fmt -p ac-backend` tren 3 file test cua toi) | 0 | `fmt-check2.log`, `fmt-check2.exit` (truoc khi format: `fmt-check1.*`, exit 1) |
| `cargo clippy -j 2 -p ac-backend --lib -- -D warnings` | 0 | `clippy-lib2.log` |
| `cargo clippy -j 2 -p ac-backend --test p3_01_container_runtime_tests --test p3_01_docker_engine_tests -- -D warnings` | 0 | `clippy-p301-tests.log` |

Phep do tren dung `CARGO_BUILD_JOBS=2`, `-j 2`, `CARGO_TARGET_DIR` rieng ngoai worktree.

## 3. Grep chung minh khong cham workspace sai cho

- `std::fs|tokio::fs|Command::new` trong `rust/crates/ac-backend/src/container/`: **khong co** `std::fs`/`tokio::fs`/`std::process::Command::new`; cac khop duy nhat la `ContainerCommand::new(...)` (builder thuan tuy, khong thuc thi gi) o `command.rs`.
- Trong cac test `p3_01*`: chi co 1 khop `std::fs::read_to_string(&key_path)` o `p3_01_container_runtime_tests.rs:371` (doc khoa SSH test cua harness, khong phai workspace cua nguoi dung).
- Moi lenh container chay qua `SshCore::exec` tren host tu xa; mount nguon luon di qua `WsPath` (da kiem chung boi `spec_validation_rejects_unsafe_fields` va `docker inspect` that: chi 3 bind mount khai bao).

## 4. Podman

`podman` **khong co tren PATH** (kiem lai bang `command -v podman` -> `podman: not on PATH`). **Podman chua duoc thu that: UNVERIFIED.** Chi co test thuan (command builder, escape, validation) cho nhanh Podman; khong co bang chung chay engine that.

## 5. Co con lai / chua xong

1. **Kiri o cac tang khac con nguyen** (khong thuoc crate/pham vi toi duoc phep sua trong task nay, va dang co test cua agent khac): `LocalKiri` backend/router trong `ac-backend` (`router.rs`, `backends.rs`, `lib.rs`, `runtime_config.rs`), test `kiri_router_e2e_tests.rs`, `phase3_backends_tests.rs`, `p1_01_execution_backend_tests.rs`, `p1_04_router_policy_tests.rs`; `ac-daemon` (`handlers.rs`, `lib.rs`, test `kiri_and_daemon_bugs_tests.rs`, `p2_09_runtime_settings_tests.rs`); `ac-agent` (`builtin_plugins.rs`, `lib.rs`, `production_features_tests.rs`); `ac-ported-deepseek` (`recurrence.rs`, nhieu kha nang la tu ngau nhien khong lien quan - can kiem lai). Tong 296 lan xuat hien/18 file (grep `(?i)kiri` tren `rust/crates`). Go tron can mot task rieng, vi dung toi hop dong router/daemon/UI va test cua agent khac.
2. Co `KIRI_UNVERIFIED`: grep tren toan repo (tru `target`) **khong thay** ten nay o bat ky dau; neu co o tai lieu/co cau hinh khac thi nen go cung luc voi muc 1.
3. `cargo clippy -p ac-backend --all-targets -- -D warnings` KHONG sach: 40 loi `expect_used` nam het trong `tests/ssh_core_tests.rs` (file co san, toi khong sua). Voi tieu chuan du an (`COMMANDS.md`: `-p <crate> --lib`) va voi hai target test cua toi thi sach (exit 0). Log: `clippy-after2.log`, `clippy-after2.exit` (exit 101).
4. Noi `ContainerHost` vao `ExecutionBackend::spawn()` cho T2B/T3 (I-5 tron ven) van la viec cua task khac (nhu REPORT.md).
5. Test live phu thuoc gateway `ac-p3-01-gw` + Docker Desktop dang chay. Script dung/go gateway: `scripts/p3-01-docker-gateway.ps1` (`-Action Up|Down`, chi tao/xoa doi tuong `ac-p3-01-*`, khoa SSH test nam ngoai repo trong `%LOCALAPPDATA%\ac-p3-01`, I-4). Log lan Up: `gateway-up.log`.
6. Co: image gateway `lscr.io/linuxserver/openssh-server:latest` KHONG pin theo digest (chi image alpine cua container duoc kiem tra la pin). Day la ha tang test, khong phai san pham; neu muon chat che I-7 cho ca ha tang thi can pin them.

## 6. De xuat noi dung DECISIONS (cho agent chinh ghi; toi khong sua DECISIONS.md)

**D-0xx - C8: php-wasm va kiri khong thuoc v1 (xac nhan sau P3-01).**
- Kiri: LOAI KHOI v1. Ly do: khong chay duoc tren Android; CLI chua tung duoc xac minh (khong co bang chung chay that). `ContainerRuntime` chi gom `None`/`Docker`/`Podman`. Da go khoi `ContainerRuntime`, builder, probe, ma loi o P3-01 (nhanh `swarm/p301`).
- Viec con lai (task rieng): go `LocalKiri` backend/router/daemon/agent plugin va cac test lien quan; go moi co/feature flag `KIRI_UNVERIFIED` neu ton tai o noi khac (khong tim thay trong repo tai thoi diem nay). Khong duoc tai gioi thieu kiri truoc khi co CLI xac minh duoc tren thiet bi that kem bang chung chay.
- php-wasm: KHONG co trong v1 (khong co bang chung build/chay tren Android); tai xet chi khi co spike chay that + bang chung va quyet dinh moi cua con nguoi.
- Docker: DA XAC MINH voi engine that (Docker Desktop 29.10.1, alpine pin digest, I-7). Podman: CHUA THU THAT (UNVERIFIED, khong co tren host).
- Cac thanh phan ngoai v1 phai bi chan o bien dich/khai bao (khong chi an UI) de khong co duong chay am tham.
