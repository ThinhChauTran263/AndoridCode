# Báo cáo QA — Giai đoạn 4 (GĐ4) & Tổng kết Toàn Hệ thống (970 / 970 Manifest)

- **Ngày kiểm định:** 16/12/2026
- **Phạm vi GĐ4:** 32 bộ skin theo mùa / sự kiện (**23 bộ công khai** trong `avatars/skins/seasonal/` + **9 bộ fan-inspired `ip_flag = chi-dung-noi-bo`** cách ly tuyệt đối trong `avatars/internal-only/`) = **516 dòng manifest** (`484` avatar × 7 cỡ = **3.388 WebP** + `32` đặc tả Rive `.rive-spec.md`).
- **Kết luận tổng thể GĐ1 → GĐ4:** **HOÀN TẤT 970 / 970 DÒNG MANIFEST (`914 qa-pass` + `56 rive-spec-ready`, 0 lỗi QA, 0 rò rỉ bản quyền).**

---

## 1. Tiến độ Manifest Toàn Dự Án (`avatar-manifest.csv`)

| Giai đoạn | Tổng dòng | Avatar / Lớp / Runtime (`qa-pass`) | Đặc tả Rive (`rive-spec-ready`) | WebP xuất (đủ cỡ) | Dung lượng WebP |
|---|---:|---:|---:|---:|---:|
| **GĐ1** — Hệ lõi Đội Hình + 6 trạng thái + Glyph | 72 | 71 | 1 | 440 | 2,16 MB |
| **GĐ2** — 12 Lớp tiến hoá + Cảm biến/Haptic + 2 Widget | 14 | 14 | 0 | 36 (+7 widget) | 0,07 MB |
| **GĐ3** — 9 Skin Free + 14 Skin Premium | 368 | 345 | 23 | 2.415 | 10,26 MB |
| **GĐ4** — 23 Skin Seasonal + 9 Skin `internal-only/` | 516 | 484 | 32 | 3.388 | 12,86 MB |
| **TỔNG CỘNG (56 bộ)** | **970** | **914 `qa-pass`** | **56 `rive-spec-ready`** | **6.279** | **25,35 MB** |

> Khớp **100% chính xác** với bảng tổng hợp mục 11 của `AndroidCode-Avatar-Production-Bible.md`: **970 dòng manifest**, **56 bộ**, **6.279 file WebP**!

---

## 2. Contact Sheets & Trình xem trực quan (Offline Gallery)

- **Mở xem toàn bộ 56 bộ trong 1 trang (Chrome/Edge):** `avatars/gallery.html` (lọc theo Lõi / Free / Premium / Seasonal / Internal-Only, đổi nền Light `#FAF9F5` / Dark `#0E1116`, đổi cỡ `16/24/48/96/128px`).
- **Tổng quan GĐ4 — 23 Skin Seasonal công khai:** `avatars/qa/gd4-seasonal-overview.png`
- **Tổng quan GĐ4 — 9 Skin `internal-only/` (cảnh báo đỏ, không phát hành):** `avatars/qa/gd4-internal-overview.png`
- **Contact sheet chi tiết từng bộ (56 bộ):** `avatars/qa/<set>-contact.png`

---

## 3. Kiểm định Bản quyền & Cách ly Nội bộ (Bắt buộc)

| Nhóm | Quy tắc Guard | Cách ly & Kiểm chứng |
|---|---|---|
| **9 bộ fan-inspired** (`s-vinyl`, `s-comic`, `s-emblem`, `w-chibi`, `w-grimoire`, `w-objects`, `mu-quy-do`, `mu-huy-hieu`, `mu-chuong-trinh`) | `G-HERO`, `G-WIZ`, `G-MU` | Đặt **100% tách biệt** trong `avatars/internal-only/<set>/` kèm `README-INTERNAL-ONLY.md`. `SkinRegistryTest` (Gradle JUnit) khẳng định **0 bộ** `mu-*`/`s-*`/`w-*` xuất hiện trong `SkinRegistry.RELEASE_SKINS`. Ngực áo `mu-quy-do` & `mu-chuong-trinh` trống hoàn toàn ngoài số áo vector; 4 nhà phù thủy tự sáng tác; 10 anh hùng màu nguyên bản không chữ/logo/diễn viên. |
| **7 bộ thẩm mỹ quân đội** (`a-patch`, `a-nvg`, `quan-su`, `a-poster`, `a-dogtag`, `a-convoy`, `a-kit`) | `G-ARMY` | 0 ngôi sao quân đội, 0 con dấu/phù hiệu đơn vị thật, 0 cờ quốc gia, 0 súng/vũ khí; quân y dùng chữ thập xanh lá. |
| **5 bộ Hacker** (`h-ascii`, `h-mask`, `h-keycap`, `h-glitch`, `h-heist`, `h-bbs`) | `G-BASE` | Mặt nạ hình học tự sáng tác, tuyệt đối không dùng mặt nạ Guy Fawkes. |
| **Toàn bộ 56 bộ** | `G-BASE` | 100% vector thuần (`0 <image>`, `0 <text>`, `0 <filter>`), không ảnh AI, không trace pixel, không font ngoài. |

---

## 4. Lệnh dựng lại & kiểm thử toàn hệ thống

```powershell
# Dựng lại toàn bộ 4 giai đoạn (56 bộ, 6.279 WebP, contact sheets, gallery.html)
python avatars/tools/build_avatars.py --phase all

# Chạy toàn bộ unit test Kotlin/Compose/Glance (12/12 test gồm 10.000 seed tất định + khớp JS)
Set-Location avatars/compose
.\gradlew.bat testDebugUnitTest
```
