# Rive State Machine Spec — `thoi-tiet.riv` (Trạm Khí Tượng)

- **Tầng:** `free` · **Bản quyền:** `goc` · **Phong cách:** Liquid chrome kim loại ánh cầu vồng Y2K
- **Thành viên đại diện (đủ 6 trạng thái):** `mat-troi`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `thoi-tiet.riv` (`< 300 KB`).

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
- **idle (3.4s loop):** Phản chiếu tĩnh
- **thinking (1.4s loop):** Ánh kim chảy lăn tăn
- **working (0.75s loop):** Gợn sóng ánh cầu vồng
- **success (780ms one-shot → idle):** Lóe sáng vàng kim
- **error (420ms rung 2 nhịp → giữ):** Chrome ngả đỏ méo
- **sleeping (6.0s loop, 70% opacity):** Thở chậm + đường zigzag zzz không chữ
- **disabled:** Khung `sleeping` tĩnh `40%` opacity; tắt lặp khi `ANIMATOR_DURATION_SCALE == 0`.

## 4. Ánh xạ thành viên (10 thành viên)

| # | Slug thành viên | Ánh xạ hệ lõi |
|---:|---|---|
| 1 | `mat-troi` | Ánh xạ vai lõi #1 |
| 2 | `may` | Ánh xạ vai lõi #2 |
| 3 | `set` | Ánh xạ vai lõi #3 |
| 4 | `giot-mua` | Ánh xạ vai lõi #4 |
| 5 | `bong-tuyet` | Ánh xạ vai lõi #5 |
| 6 | `loc-xoay` | Ánh xạ vai lõi #6 |
| 7 | `cau-vong` | Ánh xạ vai lõi #7 |
| 8 | `trang` | Ánh xạ vai lõi #8 |
| 9 | `gio` | Ánh xạ vai lõi #9 |
| 10 | `nhiet-ke` | Ánh xạ vai lõi #10 |
