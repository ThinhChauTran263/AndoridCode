# P4-05 - khong thuc hien (phu thuoc chua dong + can so do thuc)

DoD (Ke hoach muc 7, Dot 4):
- Benchmark pnpm install: Tang 1 nhanh hon Tang 2A >= 3x (so voi so do that P0-06).
- Tu choi goi gia mao (sai Ed25519 / SHA-256 / PrefixMismatch), kill giua chung tu rollback sach.
- Canh bao dung khi chay o user phu / work profile.

Ly do khong lam trong nhanh swarm/p3-05:
1. tasks.yaml: P4-02 = TODO, P4-03 = NEEDS_DEVICE, P4-04 = TODO. P4-05 depends tren ca ba; chua dong thi khong the nghiem thu.
2. Benchmark can goi pack that tu workflow packs.yml (P4-02) + may that/emulator; khong co so do P0-06 de so sanh tai worktree nay.
3. Cac file lien quan (pack_installer.rs, ExternalTermuxBackend/termux.rs, BackendRouter) thuoc agent p4-02-packkey, p4-03-termux, proot-chain; theo yeu cau phai bao cao thay vi sua.

Trang thai de xuat: P4-05 giu TODO, cho P4-02/03/04 DONE roi chay lai.
