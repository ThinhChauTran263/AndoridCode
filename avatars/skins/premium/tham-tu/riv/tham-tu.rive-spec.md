# Rive State Machine Spec — `tham-tu.riv` (Văn Phòng Thám Tử)

- **Tầng:** `premium` · **Bản quyền:** `goc` · **Phong cách:** Mực đen trắng noir + 1 điểm đỏ
- **Thành viên đại diện (đủ 6 trạng thái):** `kinh-lup`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `tham-tu.riv` (`< 300 KB`).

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
- **idle (3.4s loop):** Mưa rèm mờ
- **thinking (1.4s loop):** Chỉ đỏ nối manh mối
- **working (0.75s loop):** Đèn pin quét
- **success (780ms one-shot → idle):** Đóng dấu hoàn tất
- **error (420ms rung 2 nhịp → giữ):** Cảnh báo kính vỡ
- **sleeping (6.0s loop, 70% opacity):** Thở chậm + đường zigzag zzz không chữ
- **disabled:** Khung `sleeping` tĩnh `40%` opacity; tắt lặp khi `ANIMATOR_DURATION_SCALE == 0`.

## 4. Ánh xạ thành viên (10 thành viên)

| # | Slug thành viên | Ánh xạ hệ lõi |
|---:|---|---|
| 1 | `kinh-lup` | Ánh xạ vai lõi #1 |
| 2 | `mu-phot` | Ánh xạ vai lõi #2 |
| 3 | `bong-ao-khoac` | Ánh xạ vai lõi #3 |
| 4 | `den-ban` | Ánh xạ vai lõi #4 |
| 5 | `may-chu` | Ánh xạ vai lõi #5 |
| 6 | `van-tay` | Ánh xạ vai lõi #6 |
| 7 | `o-khoa` | Ánh xạ vai lõi #7 |
| 8 | `bang-manh-moi` | Ánh xạ vai lõi #8 |
| 9 | `den-pin` | Ánh xạ vai lõi #9 |
| 10 | `phong-bi` | Ánh xạ vai lõi #10 |
