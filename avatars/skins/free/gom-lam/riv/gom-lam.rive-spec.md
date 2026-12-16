# Rive State Machine Spec — `gom-lam.riv` (Gốm Lam)

- **Tầng:** `free` · **Bản quyền:** `goc` · **Phong cách:** 3D gốm men lam Bát Tràng / men ngọc (2.5D vector)
- **Thành viên đại diện (đủ 6 trạng thái):** `am-tra`
- **Runtime chính hiện tại:** Jetpack Compose (`AvatarAnimations.kt` + WebP fallback 7 cỡ). File này đặc tả chi tiết để motion designer dựng `gom-lam.riv` (`< 300 KB`).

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
- **idle (3.4s loop):** Thở nhẹ scale 1→1.02
- **thinking (1.4s loop):** Vệt hơi xoắn từ vòi
- **working (0.75s loop):** Hơi phụt nhịp 0.8s
- **success (780ms one-shot → idle):** Mắt cong + tia sáng vàng kim
- **error (420ms rung 2 nhịp → giữ):** Vết rạn chân chim đỏ
- **sleeping (6.0s loop, 70% opacity):** Thở chậm + đường zigzag zzz không chữ
- **disabled:** Khung `sleeping` tĩnh `40%` opacity; tắt lặp khi `ANIMATOR_DURATION_SCALE == 0`.

## 4. Ánh xạ thành viên (10 thành viên)

| # | Slug thành viên | Ánh xạ hệ lõi |
|---:|---|---|
| 1 | `am-tra` | Ánh xạ vai lõi #1 |
| 2 | `chum` | Ánh xạ vai lõi #2 |
| 3 | `lo-la` | Ánh xạ vai lõi #3 |
| 4 | `nghien-muc` | Ánh xạ vai lõi #4 |
| 5 | `bat-nap` | Ánh xạ vai lõi #5 |
| 6 | `ho-lo` | Ánh xạ vai lõi #6 |
| 7 | `lu-huong` | Ánh xạ vai lõi #7 |
| 8 | `ca-cham` | Ánh xạ vai lõi #8 |
| 9 | `chuong` | Ánh xạ vai lõi #9 |
| 10 | `chen-doi` | Ánh xạ vai lõi #10 |
