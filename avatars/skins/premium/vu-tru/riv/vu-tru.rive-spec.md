# Rive State Machine Spec — `vu-tru.riv` (Sứ Mệnh)

- **Tầng:** `premium` · **Bản quyền:** `goc` · **Phong cách:** Phù hiệu thêu satin viền vắt sổ sứ mệnh vũ trụ
- **Thành viên đại diện (đủ 6 trạng thái):** `ten-lua`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `vu-tru.riv` (`< 300 KB`).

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
- **idle (3.4s loop):** Trên bệ phóng
- **thinking (1.4s loop):** Quỹ đạo nét đứt
- **working (0.75s loop):** Phóng lửa thêu
- **success (780ms one-shot → idle):** Vòng sao vàng quỹ đạo
- **error (420ms rung 2 nhịp → giữ):** Viền đỏ cảnh báo
- **sleeping (6.0s loop, 70% opacity):** Thở chậm + đường zigzag zzz không chữ
- **disabled:** Khung `sleeping` tĩnh `40%` opacity; tắt lặp khi `ANIMATOR_DURATION_SCALE == 0`.

## 4. Ánh xạ thành viên (10 thành viên)

| # | Slug thành viên | Ánh xạ hệ lõi |
|---:|---|---|
| 1 | `ten-lua` | Ánh xạ vai lõi #1 |
| 2 | `xe-tu-hanh` | Ánh xạ vai lõi #2 |
| 3 | `kinh-thien-van` | Ánh xạ vai lõi #3 |
| 4 | `ve-tinh` | Ánh xạ vai lõi #4 |
| 5 | `tram-khong-gian` | Ánh xạ vai lõi #5 |
| 6 | `tau-do-bo` | Ánh xạ vai lõi #6 |
| 7 | `khoang-tau` | Ánh xạ vai lõi #7 |
| 8 | `mu-phi-hanh-gia` | Ánh xạ vai lõi #8 |
| 9 | `tau-tham-do` | Ánh xạ vai lõi #9 |
| 10 | `chao-ang-ten` | Ánh xạ vai lõi #10 |
