# Báo cáo QA — Giai đoạn 2 (GĐ2): Tiến hoá, Cảm biến, Haptic & Widget Glance

- **Ngày kiểm định:** 16/12/2026
- **Phạm vi:** 14 hạng mục manifest GĐ2 — 12 lớp vector tiến hoá (`core-doi-hinh/evolution/`), 36 WebP overlay (48/96/192), parallax con quay hồi chuyển (`AvatarSensors.kt`), haptic feedback (`AvatarHaptics.kt`), và 2 widget Jetpack Glance (`widget-small` 2×2 & `widget-medium` 4×2).
- **Kết luận tổng thể:** **ĐẠT (14 / 14 hạng mục manifest `qa-pass`).**

---

## 1. Tiến độ Manifest GĐ2 (`avatar-manifest.csv`)

| Hạng mục | Số dòng | Trạng thái | Đầu ra chính |
|---|---:|---|---|
| 5 lớp cấp tiến hoá (`evo-l1-tap-su` → `evo-l5-huyen-thoai-vang`) | 5 | `qa-pass` | 5 SVG + 15 WebP (48/96/192) |
| 2 lớp thời gian (`evo-dust`, `evo-faded`) | 2 | `qa-pass` | 2 SVG + 6 WebP (48/96/192) |
| 5 huy chương (`evo-medal-{bug,release,review,night,streak}`) | 5 | `qa-pass` | 5 SVG + 15 WebP (48/96/192) |
| 2 widget màn hình chính (`widget-small`, `widget-medium`) | 2 | `qa-pass` | `AvatarWidget.kt` + 7 WebP preview trong `avatars/widgets/` |
| **Tổng GĐ2** | **14** | **14 `qa-pass`** | Cộng dồn GĐ1+GĐ2: **86 / 970** |

---

## 2. Contact Sheets QA GĐ2
- Chồng 7 lớp tiến hoá × 6 trạng thái + 5 huy chương (Light & Dark): `avatars/qa/doi-hinh-evolution-contact.png`
- Widget Glance Small 2×2 (6 trạng thái) + Medium 4×2 (đội hình 4 bot, Light & Dark): `avatars/qa/widgets-contact.png`

---

## 3. Kiểm định Checklist 8.2 & Nghiệm thu 8.3 (phần GĐ2)

| Hạng mục | Kết quả | Bằng chứng |
|---|---|---|
| Thuần vector, `viewBox="0 0 512 512"`, layer `evo-*` | **ĐẠT** | 12/12 SVG hợp lệ XML, 0 `<image>`, 0 `<text>`, 0 `<filter>` |
| Không che số áo trên cả 6 trạng thái | **ĐẠT** | Kiểm tra trực quan ma trận 7 × 6 trên `doi-hinh-evolution-contact.png`: số áo `#9` rõ 100% ở mọi cấp 1–5 và lớp bụi/phai |
| Phạm vi glow/aura ≤ 16px cách mép (`R ≤ 240px`) | **ĐẠT** | Cấp 4–5 đạt bán kính tối đa `230 px ≤ 240 px`; 5 huy chương và lớp trim nằm gọn trong `R ≤ 220 px` |
| `computeEvolution` (6 cấp + bụi/phai + 5 huy chương) | **ĐẠT** | `EvolutionEngineTest` PASS (kiểm tra đồng thời XP + điều kiện, bụi 3–7d, phai >7d, ngủ đông >30d, tối đa 3 huy chương, cờ tắt tiến hoá) |
| Parallax con quay (`TYPE_GAME_ROTATION_VECTOR`) & Haptic | **ĐẠT** | `AvatarSensors.kt` + `AvatarHaptics.kt` biên dịch xanh, `AvatarSensorsHapticsTest` PASS (lọc thông thấp ±4dp, tắt ở ≤48dp / reduceMotion / tiết kiệm pin, `CONFIRM`/`REJECT` API 30+ fallback `VIRTUAL_KEY`) |
| Widget Glance ảnh tĩnh WebP | **ĐẠT** | `SmallBotAvatarWidget` (2×2) & `MediumSquadAvatarWidget` (4×2) dùng `WidgetWebpResolver` nạp WebP tĩnh |
| Dung lượng WebP cộng dồn hệ lõi | **ĐẠT** | 440 WebP (GĐ1) + 36 WebP (GĐ2 = 73,5 KB) = **2,227 MB < 3,0 MB** |
