# Rive State Machine Specification — `doi-hinh.riv` (Hệ lõi Đội Hình)

> **Vai trò:** Đặc tả kỹ thuật đầy đủ cho motion designer dựng file nhị phân `avatars/core-doi-hinh/riv/doi-hinh.riv` (ngân sách dung lượng `< 300 KB`). Trong bản phát hành hiện tại, toàn bộ logic hoạt ảnh tương ứng chạy trực tiếp trên Jetpack Compose bằng `avatars/compose/src/main/java/dev/androidcode/avatars/AvatarAnimations.kt` và `AvatarRenderer.kt`.

---

## 1. Artboard & Khung hình chuẩn

| Thuộc tính | Giá trị |
|---|---|
| Tên Artboard chính | `DoiHinhMaster` |
| Tên Artboard glyph | `DoiHinhGlyph24` |
| Kích thước | `512 × 512 px` (gốc toạ độ góc trên-trái) |
| Vùng an toàn | Lề `48 px` (`[48..464]`), nằm gọn trong vòng tròn crop `Ø 440 px` (tâm `(256, 256)`, `R ≤ 220`) |
| Đường chân đế | Đế tròn đặt tại `cy = 428..441 px`, `rx = 92 px`, `ry = 17 px` |
| FPS chuẩn | `60 fps` |
| Ngân sách dung lượng | `< 300 KB` (dùng chung 1 rig tham số cho toàn bộ 14 dáng × 16 palette × 6 pattern × 99 số áo) |
| Nguồn vector nhập | `core-doi-hinh/src/{base.svg, figure_*.svg, jersey_pattern_*.svg, accessory_*.svg}` |

---

## 2. Phân cấp Layer (đồng bộ 1-1 với SVG chuẩn mục 8.2)

```text
DoiHinhMaster (512×512)
├── state-bg                 # Vòng trạng thái (r=202, sw=8..11) + khung lưới khung thành (success)
├── evo-aura                 # [GĐ2] Hào quang cấp 4–5 (level >= 4) & streak glow (streak >= 3)
├── base                     # Đế tròn màu nhóm (baseIndex 0..7) + bóng tiếp xúc + viền kim loại (level >= 2)
├── body                     # Nhóm nhân vật có gốc pivot tại chân đế (256, 424)
│   ├── bench                # Ghế dự bị (chỉ hiện ở state = 5 sleeping)
│   ├── legs                 # 2 chân + tất + giày + vạch tất sọc (tat-soc)
│   ├── torso_pivot (256,290)# Nhóm xoay/nhún thân trên
│   │   ├── arms             # Tay trái/phải theo figure + state
│   │   ├── shorts           # Quần đấu (ẩn với coach/assistant-coach)
│   │   ├── jersey           # Áo đấu / áo khoác dài (tô màu runtime theo palette.primary)
│   │   ├── pattern          # Clip vào jersey: 6 nhóm con (plain..chevron) + cổ áo + bib (du-bi)
│   │   ├── evo-trim         # [GĐ2] Viền cổ/tay áo cấp 1–2 (không che số áo)
│   │   ├── number           # 2 chữ số vector path (0–9, không dùng live text), căn (256, 268)
│   │   ├── evo-medals       # [GĐ2] Tối đa 3 huy chương góc ngực phải (level >= 3, tách khỏi vùng số áo)
│   │   └── accessory        # Phụ kiện gắn thân: băng đội trưởng, khăn, băng tay, còi, thẻ vàng, clipboard, găng
│   └── head_pivot (256,146) # Đầu trứng bóng không mặt + cung mắt nhắm (sleeping)
├── ball                     # Bóng dưới chân / bóng sút (pivot độc lập trên mặt sân)
├── detail                   # Dấu hiệu trạng thái tiền cảnh (mũi tên phấn, vệt tốc độ, confetti + tick, thẻ đỏ + !, zzz path)
└── evo-dust                 # [GĐ2] Hạt bụi & bộ lọc giảm bão hoà (dust = 1..2) + hiệu ứng phủi bụi 800ms
```

---

## 3. State Machine: `AvatarSM`

### 3.1 Inputs bắt buộc (khớp Bible mục 6.5 & 8.2)

| Tên Input | Kiểu Rive | Miền giá trị | Ý nghĩa |
|---|---|---|---|
| `state` | `Number` | `0..5` | `0=idle`, `1=thinking`, `2=working`, `3=success`, `4=error`, `5=sleeping` |
| `level` | `Number` | `0..5` | Cấp tiến hoá: `0=Tân Binh` .. `5=Huyền Thoại Vàng` |
| `dust` | `Number` | `0..2` | `0=sạch`, `1=bụi (3–7 ngày)`, `2=phai màu (>7 ngày)` |
| `palette` | `Number` | `0..15` | Chỉ số 16 bảng màu Đội Hình (`palettes-doi-hinh.json`) |
| `pattern` | `Number` | `0..5` | `0=plain`, `1=pinstripes`, `2=hoops`, `3=sash`, `4=halves`, `5=chevron` |
| `captain` | `Boolean` | `true/false` | Bật/tắt băng đội trưởng vàng trên tay áo phải |
| `disabled` *(tuỳ chọn)* | `Boolean` | `true/false` | Khoá khung tĩnh `sleeping` ở `40%` opacity |
| `reduce_motion` *(tuỳ chọn)* | `Boolean` | `true/false` | Khi `ANIMATOR_DURATION_SCALE == 0`, nhảy thẳng khung tĩnh không lặp |
| `parallax_x`, `parallax_y` *(GĐ2)* | `Number` | `-1.0..1.0` | Dịch chuyển parallax ±4dp theo con quay hồi chuyển |
| `dust_shake` *(GĐ2)* | `Trigger` | — | Kích hoạt animation phủi bụi `800ms` khi hồi phục |

### 3.2 Các lớp (Layers) song song trong `AvatarSM`

1. **`BaseStateLayer`** — điều khiển tư thế & hoạt ảnh 6 trạng thái theo input `state` (debounce `150ms` từ UI).
2. **`PalettePatternLayer`** — đặt màu `jersey`/`pattern` theo `palette` (0–15) và bật đúng 1 trong 6 nhánh `pattern` (0–5).
3. **`CaptainLayer`** — bật nhóm `accessory/bang-doi-truong` khi `captain == true`.
4. **`EvolutionLayer`** — bật cộng dồn lớp `evo-trim` (`level >= 1`), `evo-badge` (`level >= 2`), `evo-medals` (`level >= 3`), `evo-glow` (`level >= 4`), `evo-aura-gold` (`level >= 5`).
5. **`DustLayer`** — áp dụng mờ bụi / giảm bão hoà khi `dust == 1` (-15% sat) hoặc `dust == 2` (-45% sat); nhận trigger `dust_shake` (800ms).

---

## 4. Timeline chi tiết 6 trạng thái (+ `disabled`)

| Trạng thái (`state`) | Chu kỳ / Chế độ | Keyframes & Chuyển động | Dấu hiệu viền / ≤ 24dp | Quy tắc `reduce_motion` |
|---|---|---|---|---|
| `0: idle` | `3.4s` loop (easeInOutSine) | `torso_pivot.scaleY`: `1.00 → 1.022 → 1.00`; `head_pivot.y`: `0 → -2.5px → 0`; `ball.rotation`: lắc nhẹ `±3°` | Vòng viền `state/idle` (`#9AA0A6` / `#8B949E`), opacity `0.38` | Đứng tĩnh khung `t=0` |
| `1: thinking` | `1.4s` loop (easeInOutCubic) | `head_pivot.rotation`: `-6° → -12° → -6°`; nét đứt mũi tên chiến thuật `trimEnd: 0% → 100%`; vòng đứt nét quay chậm `360° / 6s`; 2 chấm suy nghĩ nhấp nháy lệch pha `200ms` | Vòng viền vàng đứt nét `state/thinking` (`#F2B53C` / `#FFD166`) + chấm | Giữ đầu nghiêng `-10°` + mũi tên đầy đủ tĩnh |
| `2: working` | `0.75s` loop (easeInOutQuad) | `torso_pivot.rotation`: `+9° ↔ +14°`; chân đạp nhịp chạy + `ball` lăn `360°/0.75s`; 4 vệt tốc độ trượt ngang `x: +16 → -16px`; cung tiến độ xanh xoay liên tục (hoặc theo `progress 0..1`) | Vòng viền xanh dương chạy quanh `state/working` (`#2F6FD6` / `#58A6FF`) | Nghiêng `+12°` + vệt tốc độ + cung xanh tĩnh |
| `3: success` | `780ms` one-shot → tự chuyển về `idle` | `0..180ms`: bật nhảy `y: 0 → -14px`, giơ 2 tay ăn mừng; `120..420ms`: khung lưới hiện + rung nhẹ biên độ `4px`; `180..780ms`: confetti bung toả + badge dấu tick nảy `scale: 0 → 1.12 → 1.0` | Vòng viền xanh lá `state/success` (`#2E9E5B` / `#3FB950`) + tick nhỏ | Giữ khung đỉnh ăn mừng `t=450ms` tĩnh |
| `4: error` | `420ms` one-shot rung 2 nhịp → giữ khung lỗi | `0..420ms`: `body.x` rung 2 nhịp (`0 → -9 → +9 → -6 → +6 → 0`); thẻ đỏ xoay nảy từ `0° → +13°`; badge chấm than `!` scale `0 → 1.1 → 1.0`; giữ biểu cảm giật lùi `-8°` | Vòng viền đỏ `state/error` (`#D7263D` / `#FF6B6B`) + `!` | Giữ khung lỗi + thẻ đỏ tĩnh |
| `5: sleeping` | `6.0s` loop (easeInOutSine) | Hiện ghế dự bị, thân gục nhẹ `+6°`, đầu gục `+18°`, độ mờ toàn thân `70%`; thở cực chậm `scaleY: 1.00 → 1.015 → 1.00`; 3 ký hiệu zigzag `zzz` (vector path) trôi lên và mờ dần lệch pha | Vòng đứt nét mờ `state/sleeping` (`#B8BCC2` / `#6E7681`), opacity `55%` | Khung ngủ tĩnh ở `70%` opacity |
| `disabled` | Tĩnh (không chạy timeline) | Kế thừa khung tĩnh `sleeping` với tổng opacity `40%`, tắt mọi vòng viền và hiệu ứng | Không viền, opacity `40%` | Như mặc định |

---

## 5. Quy tắc chuyển tiếp (Transitions)

- Mọi chuyển đổi giữa `idle ↔ thinking ↔ working ↔ sleeping` dùng blend mượt `180ms` (`Cubic` ease-out), không giật khung.
- Chuyển vào `success` hoặc `error` dùng blend nhanh `90ms` để phản hồi tức thì cùng haptic (`CONFIRM` / `REJECT`).
- Kết thúc `success` (`780ms`, `exitTime = 1.0`) tự hồi về `idle` trong `240ms`.
- Trong `LazyColumn` / danh sách cuộn: pause Rive khi ngoài viewport; ở cỡ `≤ 24dp` không nạp Rive, chuyển thẳng sang `DoiHinhGlyph` (Compose Canvas nhẹ).
