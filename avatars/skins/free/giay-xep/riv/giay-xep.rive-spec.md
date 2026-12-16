# Rive State Machine Spec — `giay-xep.riv` (Giấy Xếp)

- **Tầng:** `free` · **Bản quyền:** `goc` · **Phong cách:** 2.5D origami giấy gấp thành ký hiệu code
- **Thành viên đại diện (đủ 6 trạng thái):** `hac-ngoac`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `giay-xep.riv` (`< 300 KB`).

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
- **idle (3.4s loop):** Nếp gấp thở nhẹ
- **thinking (1.4s loop):** Mẩu giấy gấp trên đầu
- **working (0.75s loop):** Cánh gập mở theo nhịp
- **success (780ms one-shot → idle):** Mở bung tạo sao giấy
- **error (420ms rung 2 nhịp → giữ):** Cánh nhàu nghiêng đỏ
- **sleeping (6.0s loop, 70% opacity):** Thở chậm + đường zigzag zzz không chữ
- **disabled:** Khung `sleeping` tĩnh `40%` opacity; tắt lặp khi `ANIMATOR_DURATION_SCALE == 0`.

## 4. Ánh xạ thành viên (10 thành viên)

| # | Slug thành viên | Ánh xạ hệ lõi |
|---:|---|---|
| 1 | `hac-ngoac` | Ánh xạ vai lõi #1 |
| 2 | `cao-lambda` | Ánh xạ vai lõi #2 |
| 3 | `chim-mui-ten` | Ánh xạ vai lõi #3 |
| 4 | `oc` | Ánh xạ vai lõi #4 |
| 5 | `ech-cham-phay` | Ánh xạ vai lõi #5 |
| 6 | `ca-voi-tilde` | Ánh xạ vai lõi #6 |
| 7 | `tho-thang` | Ánh xạ vai lõi #7 |
| 8 | `buom-gach` | Ánh xạ vai lõi #8 |
| 9 | `rua-ngoac` | Ánh xạ vai lõi #9 |
| 10 | `ca-chep-vo-cuc` | Ánh xạ vai lõi #10 |
