# Rive State Machine Spec — `thi-nghiem.riv` (Phòng Giả Kim)

- **Tầng:** `free` · **Bản quyền:** `goc` · **Phong cách:** Pixel art 16-bit sắc nét bằng lưới vector
- **Thành viên đại diện (đủ 6 trạng thái):** `binh-cau`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `thi-nghiem.riv` (`< 300 KB`).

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
- **idle (3.4s loop):** Dung dịch lặng
- **thinking (1.4s loop):** Bọt khí nhỏ
- **working (0.75s loop):** Sôi sùng sục + hơi
- **success (780ms one-shot → idle):** Lóe sáng sao vàng
- **error (420ms rung 2 nhịp → giữ):** Dung dịch đỏ nứt
- **sleeping (6.0s loop, 70% opacity):** Thở chậm + đường zigzag zzz không chữ
- **disabled:** Khung `sleeping` tĩnh `40%` opacity; tắt lặp khi `ANIMATOR_DURATION_SCALE == 0`.

## 4. Ánh xạ thành viên (10 thành viên)

| # | Slug thành viên | Ánh xạ hệ lõi |
|---:|---|---|
| 1 | `binh-cau` | Ánh xạ vai lõi #1 |
| 2 | `ong-nghiem` | Ánh xạ vai lõi #2 |
| 3 | `noi-phu-thuy` | Ánh xạ vai lõi #3 |
| 4 | `den-con` | Ánh xạ vai lõi #4 |
| 5 | `kinh-hien-vi` | Ánh xạ vai lõi #5 |
| 6 | `nam-cham` | Ánh xạ vai lõi #6 |
| 7 | `da-triet-gia` | Ánh xạ vai lõi #7 |
| 8 | `ong-chung-cat` | Ánh xạ vai lõi #8 |
| 9 | `sach-cong-thuc` | Ánh xạ vai lõi #9 |
| 10 | `binh-tam-giac` | Ánh xạ vai lõi #10 |
