# P4-05 Nghiem thu Dot 4 - ma tran tieu chi vs bang chung (KHONG DONE)

Trang thai de xuat: NEEDS_DEVICE (PARTIAL_ACCEPTANCE). Nguon tieu chi: Ke hoach Dot 4, Thiet ke 2.6. Phu thuoc: P4-02 (NEEDS_DEVICE / NEEDS_CI_RUN), P4-03 (NEEDS_DEVICE), P4-04 (DONE, EMULATOR_ACCEPTED).

| # | Tieu chi Dot 4 | Ket qua | Bang chung / ly do |
|---|---|---|---|
| 1 | pnpm install tren T1 (LocalPack) nhanh >= 3x so voi T2A theo so do that cua P0-06 | KHONG CO BANG CHUNG | Chua build pack that nao (khong co pack-*.tar.zst / manifest trong worktree), P4-02 cho workflow_dispatch tren GitHub. Khong co so do T1. Moc T2A: 5988 ms (docs/spike/REPORT-dot0.md). Khong the tinh ti le. |
| 2 | Pack gia / sai chu ky / sua 1 byte / sai prefix bi tu choi truoc khi giai nen | PASS (host) | P4-01: bad_signature_is_rejected_before_any_extraction, prefix_mismatch_is_rejected_even_when_signed, injected_keys_reject_a_manifest_modified_by_one_byte, injected_keys_reject_a_signature_modified_by_one_byte_or_a_stranger, path_traversal_entries_are_rejected_and_rolled_back, pack_install_rpc_verifies_ed25519_extracts_and_rejects_tampered (xem .agent/evidence/P4-01/REPORT.md). Chua thu bang pack that tren thiet bi. |
| 3 | Kill giua chung khi cai pack -> rollback ve trang thai cu / prefix rong | PASS (host, mo phong crash theo pha) | crash_after_every_phase_recovers_to_exact_previous_or_committed_state, crash_on_fresh_install_rolls_back_to_empty_prefix_and_install_auto_recovers. Chua kill tien trinh that tren may sach voi 3 pack (REPORT P4-01 muc 4.4). |
| 4 | Canh bao / chan user phu (work profile, multi-user) | PARTIAL | Rust: PackInstallError::SecondaryUser (keys.rs:129) -> PackFlowError SECONDARY_USER. Phia Kotlin chua co Process.myUserHandle()/canh bao UI (grep android/app/src khong thay); android_user_id lay tu env ANDROIDCODE_ANDROID_USER_ID. UNVERIFIED tren thiet bi. |
| 5 | Cai 3 pack tren may sach (API 28/35, arm64 + x86_64) | NEEDS_DEVICE / NEEDS_CI_RUN | P4-02: packs.yml ghim SHA + smoke API 28/35 moi PASS cuc bo (check-workflow, check-repro); chua chay tren GitHub. |
| 6 | Termux 8022 / RUN_COMMAND tren thiet bi | NEEDS_DEVICE | P4-03: DONE o muc host; RUN_COMMAND can thiet bi that. |

## Con thieu
- Build pack that (can workflow_dispatch tren GitHub hoac build cuc bo) roi do pnpm install tren T1 so voi T2A 5988 ms.
- Cai 3 pack + kill giua chung tren RF8M718CK6F.
- Canh bao user phu phia Kotlin.
