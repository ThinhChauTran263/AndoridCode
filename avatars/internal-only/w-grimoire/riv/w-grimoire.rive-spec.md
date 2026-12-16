# Rive State Machine Spec — `w-grimoire.riv` (Trang Sách Cổ (Nội bộ))

- **Tầng:** `seasonal` · **Bản quyền:** `chi-dung-noi-bo` · **Phong cách:** Minh họa mực nâu nhũ vàng giấy da (G-WIZ, nội bộ)
- **Thành viên đại diện (đủ 6 trạng thái):** `hieu-truong-rau-bac-ao-choang-sao`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `w-grimoire.riv` (`< 300 KB`).

> **CẢNH BÁO BẢN QUYỀN (`chi-dung-noi-bo`):** Bộ fan-inspired CHỈ DÙNG NỘI BỘ, không đóng gói vào build phát hành công khai.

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
| 1 | `hieu-truong-rau-bac-ao-choang-sao` | Ánh xạ vai lõi #1 |
| 2 | `thay-doc-duoc-binh-nghi-ngut` | Ánh xạ vai lõi #2 |
| 3 | `co-thao-duoc-chau-cay-phep` | Ánh xạ vai lõi #3 |
| 4 | `thay-phong-ve-khien-phep` | Ánh xạ vai lõi #4 |
| 5 | `thu-thu-chong-sach-bay` | Ánh xạ vai lõi #5 |
| 6 | `tam-thu-choi-bay-kinh-bao-ho` | Ánh xạ vai lõi #6 |
| 7 | `huynh-truong-huy-hieu-ngoi-sao-so-tay` | Ánh xạ vai lõi #7 |
| 8 | `thay-thien-van-kinh-vien-vong` | Ánh xạ vai lõi #8 |
| 9 | `hoc-sinh-nam-nhat-mu-qua-kho` | Ánh xạ vai lõi #9 |
| 10 | `nguoi-giu-ban-do-ban-do-phep` | Ánh xạ vai lõi #10 |
