# Human Requests - viec thuc su con can con nguoi (cap nhat 2026-12-17T21:46:24+07:00)

> Cac cong HG-0/HG-1/HG-2/HG-3/HG-4 cu da xong hoac bi huy (D-021, D-031). Chi liet ke viec con lai.

## 1. Chay workflow packs.yml (P4-02) neu CI khong chay duoc tu agent
- Secret `PACK_SIGNING_KEY_B64` da co tren repo GitHub; khoa bi mat da xoa khoi may co chu dich (khong phai thieu khoa).
- Workflow chi chay bang `workflow_dispatch` (GitHub Actions > packs.yml > Run workflow). Neu agent khong chay duoc CI, P4-02 chi co bang chung bang khoa test sinh tam; xin ban bam chay 1 lan va gui link run de dong P4-02/P4-05.

## 2. Chap nhan BUG-9 (S3, OPEN, CHUA SUA)
- Diem 3 audit: spill_dir / economizer_* / CrewCoordinator dung `workspace_root/.androidcode`; tren workspace remote day la thu muc placeholder cuc bo. Giu nguyen `ToolDispatcher::new` cho v1.
- Quyet dinh can: chap nhan ton tai trong v1 (de dong), hoac giao FIX rieng chuyen sang thu muc du lieu cua app.

## 3. (Tuy chon) May arm64 16KB that
- Chi can neu muon xoa rui ro EMULATOR_ACCEPTED: chay lai libproot + guest bionic tren thiet bi arm64 16KB that. Neu khong, rui ro duoc ghi trong FINAL_REPORT.md.

## Khong con can con nguoi
- C1/C2/C5/C6/C7/C8/C11 da chot va ghi o D-031; baseline clippy+fmt (BUG-10) da duyet; khoa ky pack (HG-3) da xong; Cloud va AVF da DROPPED.

## 4. Quyet dinh: sideloadRelease co duoc mang libproot*/libtalloc* khong? (phat hien G-FULL-FINAL-3)
- Hien trang: APK sideload release (unsigned) chua 6 file libproot*/libtalloc* (tu src/sideload/jniLibs, P2-06). Ban play = 0 (I-1 PASS). Xem DISCREPANCIES.md muc G-FULL-FINAL-3.
- De xuat: (a) CHAP NHAN - T2A=GO (D-031) can libproot trong ban sideload; sua dieu kien A5/dong 98 thanh 'chi play khong co libproot' va ghi vao DECISIONS; hoac (b) KHONG CHAP NHAN - chuyen jniLibs sang src/sideloadDebug/jniLibs va ProotLinuxBackend an o sideloadRelease (se lam T2A khong dung duoc o ban release).
