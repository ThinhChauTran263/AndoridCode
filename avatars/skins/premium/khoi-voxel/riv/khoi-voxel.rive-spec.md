# Rive State Machine Spec — `khoi-voxel.riv` (Khối Voxel)

- **Tầng:** `premium` · **Bản quyền:** `goc` · **Phong cách:** 3D voxel isometric khối lập phương phát sáng
- **Thành viên đại diện (đủ 6 trạng thái):** `tac-ke`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `khoi-voxel.riv` (`< 300 KB`).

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
- **idle (3.4s loop):** Lắc nhẹ
- **thinking (1.4s loop):** 3 khối lơ lửng
- **working (0.75s loop):** Khối lưng phát sáng
- **success (780ms one-shot → idle):** Confetti khối vàng
- **error (420ms rung 2 nhịp → giữ):** Khối đỏ lệch
- **sleeping (6.0s loop, 70% opacity):** Thở chậm + đường zigzag zzz không chữ
- **disabled:** Khung `sleeping` tĩnh `40%` opacity; tắt lặp khi `ANIMATOR_DURATION_SCALE == 0`.

## 4. Ánh xạ thành viên (10 thành viên)

| # | Slug thành viên | Ánh xạ hệ lõi |
|---:|---|---|
| 1 | `tac-ke` | Ánh xạ vai lõi #1 |
| 2 | `te-te` | Ánh xạ vai lõi #2 |
| 3 | `nghe` | Ánh xạ vai lõi #3 |
| 4 | `chim-se` | Ánh xạ vai lõi #4 |
| 5 | `sua` | Ánh xạ vai lõi #5 |
| 6 | `cua` | Ánh xạ vai lõi #6 |
| 7 | `tac-ke-hoa` | Ánh xạ vai lõi #7 |
| 8 | `oc-sen` | Ánh xạ vai lõi #8 |
| 9 | `ech-dam-sen` | Ánh xạ vai lõi #9 |
| 10 | `voi-con` | Ánh xạ vai lõi #10 |
