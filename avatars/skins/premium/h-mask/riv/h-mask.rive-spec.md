# Rive State Machine Spec — `h-mask.riv` (Mặt Nạ Neon)

- **Tầng:** `premium` · **Bản quyền:** `goc` · **Phong cách:** 3D hoodie tối + mặt nạ hình học phát sáng (không Guy Fawkes)
- **Thành viên đại diện (đủ 6 trạng thái):** `mat-na-luc-giac`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `h-mask.riv` (`< 300 KB`).

## 1. Artboard & Layer Hierarchy
- Artboard: `512 × 512 px`, safe margin `48 px` (`[48..464]`), crop circle `Ø 440 px` (`R ≤ 220`), `60 fps`.
- Layer chuẩn đồng bộ SVG: `state-bg`, `base`, `body`, `jersey`, `pattern`, `number`, `accessory`, `detail`, `evo-placeholder`.

## 2. State Machine `AvatarSM` Inputs
- `state` (`Number`, `0..5`): `0=idle`, `1=thinking`, `2=working`, `3=success`, `4=error`, `5=sleeping`
- `level` (`Number`, `0..5`): Cấp tiến hoá phủ lên skin không che dấu hiệu chính
- `dust` (`Number`, `0..2`): `0=sạch`, `1=bụi`, `2=phai màu`
- `palette` (`Number`, `0..15`): Biến thể màu từ hệ lõi ánh xạ sang màu của skin
- `pattern` (`Number`, `0..5`): Biến thể hoạ tiết phụ
- `captain` (`Boolean`): Dấu hiệu đội trưởng/ngôi sao nhấn

## 3. Timeline 6 trạng thái (+ `disabled` 40% tĩnh)
- **idle (3.4s loop):** Mặt nạ thở sáng
- **thinking (1.4s loop):** Tia quét ngang
- **working (0.75s loop):** Sáng rực mã bay
- **success (780ms one-shot → idle):** Chuyển xanh lá
- **error (420ms rung 2 nhịp → giữ):** Nứt đỏ chớp
- **sleeping (6.0s loop, 70% opacity):** Thở chậm + đường zigzag zzz không chữ
- **disabled:** Khung `sleeping` tĩnh `40%` opacity; tắt lặp khi `ANIMATOR_DURATION_SCALE == 0`.

## 4. Ánh xạ thành viên (10 thành viên)

| # | Slug thành viên | Ánh xạ hệ lõi |
|---:|---|---|
| 1 | `mat-na-luc-giac` | Ánh xạ vai lõi #1 |
| 2 | `mat-na-khe` | Ánh xạ vai lõi #2 |
| 3 | `mat-na-vong` | Ánh xạ vai lõi #3 |
| 4 | `mat-na-chu-thap` | Ánh xạ vai lõi #4 |
| 5 | `mat-na-mach` | Ánh xạ vai lõi #5 |
| 6 | `mat-na-khoa` | Ánh xạ vai lõi #6 |
| 7 | `mat-na-khien` | Ánh xạ vai lõi #7 |
| 8 | `mat-na-mat` | Ánh xạ vai lõi #8 |
| 9 | `mat-na-trang` | Ánh xạ vai lõi #9 |
| 10 | `mat-na-song` | Ánh xạ vai lõi #10 |
