# Rive State Machine Spec — `a-patch.riv` (Phù Hiệu Thêu)

- **Tầng:** `premium` · **Bản quyền:** `luu-y-thuong-hieu` · **Phong cách:** Phù hiệu thêu chỉ nổi nguyên bản (G-ARMY, không dấu hiệu thật)
- **Thành viên đại diện (đủ 6 trạng thái):** `patch-mui-ten-vang`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `a-patch.riv` (`< 300 KB`).

> **Lưu ý thương hiệu (`luu-y-thuong-hieu`):** Chỉ giữ thẩm mỹ chung, không ngôi sao/con dấu/phù hiệu thật, không vũ khí.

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
- **idle (3.4s loop):** Patch phẳng
- **thinking (1.4s loop):** Chỉ sáng nhẹ
- **working (0.75s loop):** Đang khâu viền
- **success (780ms one-shot → idle):** Tab vàng hoàn tất
- **error (420ms rung 2 nhịp → giữ):** Chỉ sổ đỏ
- **sleeping (6.0s loop, 70% opacity):** Thở chậm + đường zigzag zzz không chữ
- **disabled:** Khung `sleeping` tĩnh `40%` opacity; tắt lặp khi `ANIMATOR_DURATION_SCALE == 0`.

## 4. Ánh xạ thành viên (10 thành viên)

| # | Slug thành viên | Ánh xạ hệ lõi |
|---:|---|---|
| 1 | `patch-mui-ten-vang` | Ánh xạ vai lõi #1 |
| 2 | `patch-chu-thap` | Ánh xạ vai lõi #2 |
| 3 | `patch-banh-rang` | Ánh xạ vai lõi #3 |
| 4 | `patch-tia-chop` | Ánh xạ vai lõi #4 |
| 5 | `patch-ong-nhom` | Ánh xạ vai lõi #5 |
| 6 | `patch-hong-tam` | Ánh xạ vai lõi #6 |
| 7 | `patch-ngoi-no` | Ánh xạ vai lõi #7 |
| 8 | `patch-thung-hang` | Ánh xạ vai lõi #8 |
| 9 | `patch-du` | Ánh xạ vai lõi #9 |
| 10 | `patch-nui` | Ánh xạ vai lõi #10 |
