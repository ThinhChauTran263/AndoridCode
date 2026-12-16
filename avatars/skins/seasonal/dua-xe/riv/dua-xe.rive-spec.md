# Rive State Machine Spec — `dua-xe.riv` (Đội Đua)

- **Tầng:** `seasonal` · **Bản quyền:** `goc` · **Phong cách:** 2.5D huy hiệu men cứng enamel pin viền vàng mũ đua
- **Thành viên đại diện (đủ 6 trạng thái):** `tay-dua`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `dua-xe.riv` (`< 300 KB`).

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
| 1 | `tay-dua` | Ánh xạ vai lõi #1 |
| 2 | `ky-su-duong-dua` | Ánh xạ vai lõi #2 |
| 3 | `thay-lop` | Ánh xạ vai lõi #3 |
| 4 | `bang-pit` | Ánh xạ vai lõi #4 |
| 5 | `vo-lang` | Ánh xạ vai lõi #5 |
| 6 | `tiep-nhien-lieu` | Ánh xạ vai lõi #6 |
| 7 | `den-xuat-phat` | Ánh xạ vai lõi #7 |
| 8 | `co-le` | Ánh xạ vai lõi #8 |
| 9 | `bam-gio` | Ánh xạ vai lõi #9 |
| 10 | `tai-nghe-radio` | Ánh xạ vai lõi #10 |
