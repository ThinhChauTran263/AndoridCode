# P3-01 REPORT - ContainerRuntime (Docker/Podman) tren host; kiri chi sau khi xac minh

Nhanh: `swarm/p3-01` (tach tu `swarm/p2-04` @ 174acbdf). Ngay: 2026-12-17.

## 1. Tom tat

- Them module moi `ac-backend/src/container/` voi `ContainerRuntime { None, Docker, Podman, Kiri }`, `ContainerSpec`, `ContainerMount`, `ImageRef`, `ImagePolicy`, `NetworkPolicy`, `ContainerHost`, `RuntimeProbe`, `ContainerError` (ma loi on dinh `container.*`).
- Lenh container chi chay tren host remote qua `SshCore::exec`. Khong chay docker tren may cuc bo.
- Moi tu trong lenh duoc quote qua `shell_escape` (tu chi gom `[A-Za-z0-9/._:=@-]` de tran, con lai di qua `shell_escape`).
- Mount chi nhan `WsPath` trong workspace (I-6): kiem tra o tang spec (khong `..`, khong tuyet doi, khong `:`), va kiem tra lai tren host bang `readlink -f` (symlink thoat goc -> `container.mount_outside_workspace`).
- Image: chinh sach I-7 mac dinh `RequireDigest` (`name@sha256:<64 hex>`); tag co the doi bi tu choi voi `container.image_digest_required`. Sau `pull` voi digest, doi chieu `RepoDigests` cua host, khong khop -> `container.digest_mismatch`. Tag chi cho phep khi goi ro `ImagePolicy` khac, ket qua `digest_verified=false`.
- Kiri: **UNVERIFIED**, khong viet adapter. `ContainerRuntime::Kiri` tra `ContainerError::KiriUnverified` (`container.kiri_unverified`, map sang `BackendErrorCode::SetupRequired`), khong bao gio `Ready`, `RuntimeProbe::preferred()` khong bao gio tra `Kiri`. `BackendKind::LocalKiri` khong bi dong vao; router khong sua (I-10).
- Podman: dung chung cu phap voi Docker cho tap lenh da dung; `podman version --format '{{.Client.Version}}'` CHUA kiem tren Podman that (ghi trong code va muc 6).

## 2. File thay doi

| File | Ghi chu |
| --- | --- |
| `rust/crates/ac-backend/src/container/mod.rs` | enum, loi, probe types, doc module |
| `rust/crates/ac-backend/src/container/spec.rs` | `ContainerSpec`, `ImageRef`, validate |
| `rust/crates/ac-backend/src/container/command.rs` | dung argv thuan tu spec, `to_shell` |
| `rust/crates/ac-backend/src/container/host.rs` | probe, create/pull/exec/remove qua `SshCore::exec` |
| `rust/crates/ac-backend/src/container/docker.rs`, `podman.rs` | binary + lenh version |
| `rust/crates/ac-backend/src/lib.rs` | `pub mod container;` + `pub use container::{..}` (6 dong) |
| `rust/crates/ac-backend/tests/p3_01_container_runtime_tests.rs` | 7 test (5 logic thuan, 2 live) |

Khong sua: `ac-agent`, `ac-tools`, `backends.rs`, `router.rs`, `.agent/*.md`, `.agent/tasks.yaml`.

## 3. Bang lenh va exit code

| Buoc | Ket qua | Bang chung |
| --- | --- | --- |
| Test do truoc khi code (E0432 thieu import `ContainerRuntime`...) | exit 101 (dung ky vong) | `red.log`, `red.exit` |
| `cargo test -p ac-backend --test p3_01_container_runtime_tests` (SSH that 127.0.0.1:22229) | exit 0, 7 passed, 0 ignored | `green.log`, `green.exit` |
| `cargo test -p ac-backend` | exit 0, 14 binary test deu `ok` | `gfast-test.log`, `gfast-test.exit` |
| `cargo clippy -p ac-backend --all-targets` | exit 0 | `clippy-after.log`, `clippy-after.exit` |
| `rustfmt --edition 2021 --check` lib.rs | exit 0 (sau khi sap xep lai thu tu `pub use`) | - |
| `scripts/check-fmt-regressions.ps1` | PASS, 0 drift moi vs e164df20 | in ra console |
| grep chong stub tren diff (`todo!`, `unimplemented!`, `#[ignore`, `allow(clippy`, `unwrap()`, `.expect(`) | khong co dong nao khop | in ra console |

### So sanh clippy voi baseline 174acbdf

Luu y trung thuc: `clippy-baseline.log` duoc chup o dang gon (377 dong, khong co chi tiet `-->`), nen KHONG so duoc tung vi tri. So sanh duoc la dong tong ket moi target:

- 6 target test co canh bao deu cho CUNG so luong o baseline va sau thay doi: ssh_core_tests 40, p2_02_sftp_fs_tests 46, pack_installer_tests 23, kiri_router_e2e_tests 32, phase3_backends_tests 5, p1_03_project_detector_tests 1.
- Canh bao deprecated `BackendKind::LocalKiri` co o ca hai (co san).
- Khong co target `p3_01_container_runtime_tests` va khong co target lib trong danh sach canh bao; grep `container/|p3_01` trong `clippy-after.log` = 0.
- Ket luan: 0 loi moi. Muc do chac chan: cao nhung dua tren so dem, khong phai doi chieu tung dong.

## 4. Xac minh kiri

Nguon chinh thuc da doc (luu trong `.agent/evidence/P3-01/kiri/`):

- Repo `libracoder/kiri`, HEAD `4c5fdc9d2ba1bade6b2c7c3b7806a7957f3813f6`, release moi nhat `v0.3.3` (2026-12-14). `release.txt`, `head_sha.txt`, `tree.json`, `README.md`, `features.md`, `LICENSE`, `main.rs`, `docker.rs`.
- Giay phep: `LICENSE` la Apache License 2.0 (README co badge Apache 2.0). Phan giay phep: DA XAC MINH (tu van ban).
- CLI: README mo ta kiri la thay the Docker Desktop viet bang Rust, noi chuyen Docker Engine API, co daemon + lenh `kiri setup`, `kiri run`, `kiri exec`, `kiri ps`...; huong dan cai dat chu yeu cho macOS (Homebrew/.dmg) va noi chay truc tiep tren kernel Linux.

Vi sao van **UNVERIFIED**:

1. Chua chay duoc binary `kiri` nao de lay `--help` that; moi thong tin CLI chi doc tu README/source, khong co log chay that.
2. Chua co host SSH nao co kiri de xac minh duong cai dat/daemon tren Linux host tu xa.
3. Quy tac 2.6: khong bia co CLI. Do do khong viet adapter, khong dung lai co cua docker de gia dinh kiri tuong thich.

Phuong an an toan da chon: loi co ma, khong gia `Ready`, khong bao gio duoc `preferred()` hay router chon.

## 5. Tu ra soat bat bien

| # | Danh gia |
| --- | --- |
| I-1, I-2 | Khong dong den Android/manifest/so. OK |
| I-3 | Khong co `.so` moi. OK |
| I-4 | Khong ghi key/secret; key SSH chi doc qua bien moi truong, khong in/copy. OK |
| I-5 | Tien trinh chay qua `SshCore::exec` tren host; file workspace khong duoc dong truc tiep o day, mount chi tham chieu `WsPath`. Luu y: `ContainerHost` chua duoc noi vao `ExecutionBackend::spawn()`; xem de xuat muc 7. OK co dieu kien |
| I-6 | `WsPath` + kiem tra `readlink -f` tren host. Rui ro con lai: kiem tra roi chay khong atomic (symlink bi doi giua hai buoc). Da ghi trong code. OK co ghi chu |
| I-7 | `RequireDigest` mac dinh; pull co doi chieu `RepoDigests`. Tag chi khi chon ro policy khac. OK |
| I-8 | Khong dong den host key. OK |
| I-9 | Chi them module va `pub use`; khong doi trait. OK |
| I-10 | Router khong sua; `Kiri` khong bao gio duoc chon. OK |
| I-11 | Khong dong den. OK |
| 2.2, 2.3 | Khong sua test cu, khong `#[ignore]`, khong `allow(clippy)` moi. OK |
| 2.4 | Khong `todo!`/stub. Truong hop `pull_command` cho `None`/`Kiri` tra lenh rong va fail-closed, ham goi that (`ContainerHost::pull`) tu choi truoc. OK |

Test live tren container sshd `ac-test-sshd` khong co docker/podman: probe bao khong co runtime va lenh create/pull bi tu choi co ma, khong gia thanh cong. Thu muc remote rieng `ac-p3-01-<nanos>` duoc don cuoi test.

## 6. NEEDS_HOST (can host co Docker/Podman that)

- Chay that `docker run/pull/exec/rm` va xac nhan `RepoDigests` voi image co digest that tren host co Docker.
- Xac nhan cu phap `podman version --format '{{.Client.Version}}'` va `podman image inspect --format '{{json .RepoDigests}}'` tren Podman that.
- Xac nhan `-p 127.0.0.1:P:P`, `--cpus`, `--memory`, `--network none` hoat dong tren engine that.
- Kiri: can binary `kiri` that tren host Linux de lay `--help` va xac minh bien the CLI truoc khi nghi den adapter.

Trang thai de xuat: logic dung lenh + tu choi co ma = DONE (co bang chung); chay container that = NEEDS_HOST (khong ghi DONE toan phan).

## 7. De xuat cho supervisor (khong tu sua .agent/*.md)

- `tasks.yaml` P3-01: dat `DONE_PARTIAL`/`NEEDS_HOST`, tro bang chung toi thu muc nay.
- `DISCREPANCIES.md`: them `UNVERIFIED` cho kiri CLI/--help tren host Linux (ly do muc 4).
- `DECISIONS.md`: ghi quyet dinh `ContainerRuntime::Kiri` => `container.kiri_unverified`, `preferred()` khong bao gio tra Kiri; chinh sach image mac dinh `RequireDigest`.
- Viec tiep theo (task khac): noi `ContainerHost` vao `ExecutionBackend::spawn()` cho backend T2B/T3 de tuan thu I-5 tron ven; baseline clippy nen chup lai o dang day du de so tung vi tri.
- Luu y LF->CRLF: git canh bao tren cac file moi, khong phai loi.
