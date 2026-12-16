# Rive State Machine Spec — `a-dogtag.riv` (Thẻ Bài)

- **Tầng:** `seasonal` · **Bản quyền:** `luu-y-thuong-hieu` · **Phong cách:** Thẻ bài thép khắc dập biểu tượng (G-ARMY)
- **Thành viên đại diện (đủ 6 trạng thái):** `the-mui-ten`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `a-dogtag.riv` (`< 300 KB`).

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
- **idle (3.4s loop):** Thở nhẹ / nhún nhịp êm dịu
- **thinking (1.4s loop):** Vòng đứt nét vàng quay + tín hiệu suy nghĩ
- **working (0.75s loop):** Chuyển động nhịp nhanh + vệt tốc độ / tiến độ xanh dương
- **success (780ms one-shot → idle):** Nảy ăn mừng + lấp lánh vàng + dấu tick xanh lá
- **error (420ms rung 2 nhịp → giữ):** Rung ngang 2 nhịp + dấu cảnh báo đỏ
- **sleeping (6.0s loop, 70% opacity):** Thở chậm + đường zigzag zzz không chữ
- **disabled:** Khung `sleeping` tĩnh `40%` opacity; tắt lặp khi `ANIMATOR_DURATION_SCALE == 0`.

## 4. Ánh xạ thành viên (10 thành viên)

| # | Slug thành viên | Ánh xạ hệ lõi |
|---:|---|---|
| 1 | `the-mui-ten` | Ánh xạ vai lõi #1 |
| 2 | `the-chu-thap` | Ánh xạ vai lõi #2 |
| 3 | `the-co-le` | Ánh xạ vai lõi #3 |
| 4 | `the-song` | Ánh xạ vai lõi #4 |
| 5 | `the-kinh-lup` | Ánh xạ vai lõi #5 |
| 6 | `the-hong-tam` | Ánh xạ vai lõi #6 |
| 7 | `the-tia-lua` | Ánh xạ vai lõi #7 |
| 8 | `the-hop` | Ánh xạ vai lõi #8 |
| 9 | `the-khien` | Ánh xạ vai lõi #9 |
| 10 | `the-la-ban` | Ánh xạ vai lõi #10 |
