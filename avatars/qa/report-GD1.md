# Báo cáo QA — Giai đoạn 1 (GĐ1): Hệ lõi Đội Hình + 6 trạng thái

- **Ngày kiểm định:** 16/12/2026
- **Phạm vi:** Hệ lõi **Đội Hình** (`set = bong-da` trong manifest, slug xuất `doi-hinh`) — 10 thành viên × 6 trạng thái, 10 glyph 16/24dp, 28 SVG thành phần tái sử dụng (base + 14 figure + 6 pattern + 7 accessory), bộ sinh Kotlin tất định, renderer & animation Jetpack Compose, đặc tả Rive (`doi-hinh.rive-spec.md`), gói 440 WebP fallback.
- **Kết luận tổng thể:** **ĐẠT (71/72 hạng mục `qa-pass`, 1/72 hạng mục `.riv` nhị phân ở trạng thái `rive-spec-ready` theo quy ước đề bài — đã thay thế chạy chính bằng Compose `AvatarAnimations.kt` và xuất đặc tả đầy đủ `doi-hinh.rive-spec.md`).**

---

## 1. Tiến độ Manifest GĐ1 (`avatar-manifest.csv`)

| Nhóm hạng mục | Số dòng | Trạng thái mới | Ghi chú |
|---|---:|---|---|
| 10 thành viên Đội Hình × 6 trạng thái (`idle`, `thinking`, `working`, `success`, `error`, `sleeping`) | 60 | `qa-pass` | Đủ 60 SVG master + 420 WebP (7 cỡ) |
| 10 glyph 24dp (`glyph24`) | 10 | `qa-pass` | Đủ 10 SVG glyph + 20 WebP (16px, 24px) |
| `generator` — `compose-canvas-runtime` | 1 | `qa-pass` | Module Kotlin/Compose độc lập biên dịch & test xanh |
| `generator` — `rive-state-machine` | 1 | `rive-spec-ready` | Bản chạy chính bằng `AvatarAnimations.kt`; đặc tả Rive đầy đủ tại `core-doi-hinh/riv/doi-hinh.rive-spec.md` |
| **Tổng GĐ1** | **72** | **71 `qa-pass` + 1 `rive-spec-ready`** | Các giai đoạn GĐ2–GĐ4 giữ nguyên chưa đụng chạm |

---

## 2. Ảnh Contact Sheet QA (đã render bằng `resvg` và tự kiểm tra trực quan)

- Master overview (10 thành viên Light `#FAF9F5` / Dark `#0E1116` / Silhouette đen / Glyph 16–64px):
  - `avatars/qa/doi-hinh-contact.png`
- Batch 1 (Thủ Môn, Trung Vệ, Hậu Vệ Cánh, Tiền Vệ Kiến Thiết, Tiền Vệ Cánh × 6 trạng thái + Glyph):
  - `avatars/qa/doi-hinh-batch1-contact.png`
- Batch 2 (Tiền Đạo, Đội Trưởng, Dự Bị, Trọng Tài, Huấn Luyện Viên × 6 trạng thái + Glyph):
  - `avatars/qa/doi-hinh-batch2-contact.png`
- Kiểm thử Silhouette thuần đen (10 thành viên lõi):
  - `avatars/qa/doi-hinh-silhouette-contact.png`
- Dữ liệu đo tự động chi tiết từng SVG:
  - `avatars/qa/qa-gd1-metrics.json`

### Lỗi phát hiện khi tự soi contact sheet và đã sửa dứt điểm
1. **Vượt vòng tròn crop 440px (`R > 220`):** Lần dựng đầu có 23/108 SVG hơi chạm mép vòng 440px (thẻ đỏ trạng thái `error` ở `R=222.3`, ký hiệu `zzz` trạng thái `sleeping` ở `R=231.4`, găng tay/thẻ vàng/vạt áo ở 3 glyph). Đã tinh chỉnh toạ độ vào trong → lần chạy sau `max_r = 214.95 px ≤ 220 px` (0 lỗi / 108 SVG).
2. **Găng tay phải của Thủ Môn bị thân áo che:** Đã tách găng thủ môn lên lớp tiền cảnh `accessory` và mở rộng tư thế bay người → hai găng xanh neon nổi rõ ở cả màu lẫn silhouette.
3. **Thẻ vàng lơ lửng ở `trong-tai_thinking`:** Khi tay trọng tài đưa lên cằm suy nghĩ, thẻ vàng giơ cao ở trạng thái `idle` không còn khớp vị trí tay. Đã giới hạn thẻ vàng giơ cao cho `idle`/`working`, giữ khung `thinking` sạch sẽ.
4. **Cố định phụ kiện thân khi có bóng (`ball`):** Tách `ball` ra khỏi nhóm `transform` của thân trên trong `accessory` để băng đội trưởng, còi, clipboard luôn bám khít tay áo/ngực khi nhân vật nghiêng người chạy `working`.

---

## 3. Kiểm định Checklist QA (Mục 8.2 của Bible)

| # | Hạng mục Checklist 8.2 | Trạng thái | Bằng chứng đo thực tế |
|---|---|---|---|
| 1 | SVG mở được, không ảnh raster nhúng, không text sống, không filter không hỗ trợ | **ĐẠT** | `lxml` + `resvg_py` kiểm duyệt 108/108 SVG: 0 `<image>`, 0 `<text>`, 0 `<tspan>`, 0 `<filter>`, 0 CSS `filter` |
| 2 | Đúng canvas 512×512, nội dung trong vùng an toàn 48px, nằm trong vòng tròn crop 440px | **ĐẠT** | 108/108 SVG: `viewBox="0 0 512 512"`, bbox lớn nhất `[50, 50, 461, 462] ⊂ [48..464]`, `max_r = 214.95 px ≤ 220 px` |
| 3 | Layer đặt tên đúng: `base`, `body`, `jersey`, `pattern`, `number`, `accessory`, `detail`, `evo-*` | **ĐẠT** | 108/108 SVG đủ đủ 7 nhóm bắt buộc + neo `evo-placeholder` |
| 4 | Đọc rõ ở 16dp và 24dp (glyph), số áo đọc được ở 24dp | **ĐẠT** | Kiểm tra trực quan trên `doi-hinh-contact.png` và `batch1`/`batch2`; chữ số vector path cao ≥ 52% áo đấu với viền tương phản ≥ 4.5:1 |
| 5 | Silhouette nhận ra được khi tô đen một màu | **ĐẠT** | 10/10 dáng hoàn toàn khác biệt trên `doi-hinh-silhouette-contact.png` (bay người, chống nạnh, xoạc biên, chỉ tay, bứt tốc, sút volley, giơ nắm đấm, khởi động nâng gối, giơ thẻ, áo choàng + clipboard) |
| 6 | Đạt tương phản ≥ 3:1 với nền light (`#FAF9F5`) và dark (`#0E1116`) | **ĐẠT** | Đo tự động 80 SVG hoàn chỉnh: min Light = **6.47:1**, min Dark = **3.38:1** (cả 2 đều > 3.0:1) |
| 7 | Đủ 6 trạng thái (`idle`, `thinking`, `working`, `success`, `error`, `sleeping`); chuyển trạng thái mượt | **ĐẠT** | Đủ 60 SVG + cài đặt đầy đủ 6 timeline + `disabled` (40% tĩnh) + debounce 150ms trong `AvatarAnimations.kt` |
| 8 | Lớp tiến hoá chồng đúng lên cả 6 trạng thái, không che số áo | **ĐẠT (kiến trúc GĐ1 / hoàn thiện asset ở GĐ2)** | Neo `evo-placeholder` trong SVG và vị trí `evo-trim` (cổ/tay), `evo-medals` (góc ngực phải `y=224`, tách biệt số áo `y=268`), `evo-aura` đã cài đặt sẵn trong `AvatarRenderer.kt` |
| 9 | File `.riv` có đủ input (`state`, `level`, `dust`, `palette`, `pattern`, `captain`), `< 300KB/bộ` | **N/A (spec sẵn sàng)** | Không thể xuất file nhị phân `.riv` bằng code; đã viết đầy đủ `core-doi-hinh/riv/doi-hinh.rive-spec.md` (đủ 6 input + timeline + phân lớp) và bản chạy chính bằng Compose `AvatarAnimations.kt` |
| 10 | Hoạt ảnh dừng khi bật giảm chuyển động | **ĐẠT** | `AvatarAnimations.kt` đọc `Settings.Global.ANIMATOR_DURATION_SCALE == 0f` và trả `staticMotionFrame(...)` |
| 11 | Tên file và thư mục đúng quy ước | **ĐẠT** | `avatar_doi-hinh_<variant>_<state>_<size>.webp`, `core-doi-hinh/src/doi-hinh/doi-hinh_<variant>.svg`, slug không dấu chữ thường gạch nối |
| 12 | Không chữ giả, logo, huy hiệu, thương hiệu, người thật; fan-inspired tách riêng | **ĐẠT** | 100% nguyên bản đầu trứng không mặt, áo đấu tự thiết kế, không logo/cờ/chữ; không có bộ fan-inspired trong GĐ1 |
| 13 | Bộ sinh tất định: cùng seed ra cùng avatar trên 2 lần chạy và 2 thiết bị | **ĐẠT** | Unit test Kotlin 10.000 seed: 100% giống hệt giữa 2 lần chạy và khớp 100% với JS demo trong `AndroidCode-Avatar-Production-Bible.html` |
| 14 | Widget hiển thị đúng trạng thái bằng ảnh tĩnh | **ĐẠT (code sẵn sàng, asset widget hoàn thiện ở GĐ2)** | `AvatarWidget.kt` (Glance 2×2 & 4×2) nạp ảnh WebP tĩnh qua `WidgetWebpResolver` + unit test tên file chuẩn |

---

## 4. Bảng tiêu chí nghiệm thu (Mục 8.3 của Bible)

| Hạng mục | Tiêu chí đạt | Kết quả GĐ1 | Đánh giá |
|---|---|---|---|
| Độ rõ ở cỡ nhỏ | ≥ 90% phân biệt được 2 bot khác vai trò ở 24dp | 10/10 glyph có tổ hợp màu + pattern + số áo/phụ kiện (găng neon, thẻ vàng+còi, clipboard, bib cam, băng vàng) tách biệt rõ ở 16/24px (chưa có buổi test 5 người thực tế) | **Đạt kỹ thuật** (cần test chớp 5 người nội bộ khi nghiệm thu cuối) |
| Tính nhất quán | Cùng độ dày nét, góc nhìn, tỉ lệ đầu/thân | Toàn bộ 10 nhân vật dùng chung nét viền `7px`, đầu trứng `84×98`, đế `rx=92, ry=17`, ánh sáng studio trên-trái | **ĐẠT** |
| Đủ trạng thái | 6/6 trạng thái cho mỗi biến thể bắt buộc | 60/60 biến thể × trạng thái + 10/10 glyph = 70/70 | **ĐẠT** |
| Tiến hoá | 6 cấp + 2 lớp bụi/phai + 5 huy chương | `EvolutionEngine.kt` đã vượt qua toàn bộ unit test (lớp SVG tiến hoá sản xuất ở GĐ2) | **Sẵn sàng cho GĐ2** |
| Tất định | 100% seed giống nhau khi chạy lại | **10.000 / 10.000** seed giống hệt giữa 2 lần chạy + khớp **10.000 / 10.000** với JS trong Bible HTML | **ĐẠT** |
| Hiệu năng | Danh sách 48dp mượt; `.riv < 300KB` | Bộ sinh Kotlin đạt **23,9 ms / 10.000 seed** (~2,39 µs/avatar); đường dẫn vector `DoiHinhPaths` được `lazy`-cache 1 lần duy nhất; chưa đo Android Studio Profiler trên máy thật | **Đạt CPU/code** (cần đo Profiler trên thiết bị thật khi ghép app) |
| Dung lượng | Tổng WebP fallback hệ lõi `< 3 MB` | **440 file = 2.262.300 bytes = 2,157 MB** (`< 3,0 MB`, dư 0,84 MB) | **ĐẠT** |
| Bản quyền | 0 dấu hiệu thương hiệu/nhân vật thật | 0 logo, 0 huy hiệu, 0 cờ, 0 chữ, 0 người thật | **ĐẠT** |
| Khả năng truy cập | Có `contentDescription` gồm tên bot + trạng thái | Đã cài `Modifier.semantics { contentDescription = params.contentDescription() }` + unit test xác nhận `"Deploy Bot — Đang làm"` / `"Deploy Bot — Tạm tắt"` | **ĐẠT** (cần kiểm tra TalkBack trên thiết bị thật khi ghép app) |

---

## 5. Chi tiết kiểm thử tất định, hiệu năng & dung lượng WebP

### 5.1 Kết quả Gradle JUnit (`avatars/compose`: `.\gradlew.bat testDebugUnitTest`)
- Biên dịch Android Library (`AGP 8.7.3`, `Kotlin 2.1.0`, `Compose BOM 2024.12.01`, `Glance 1.1.1`): **BUILD SUCCESSFUL**
- Tổng số test: **7 / 7 PASS** (0 fail, 0 skip)
  - `AvatarGeneratorTest.tenThousandSeeds_are100PercentDeterministicAcrossTwoRuns_andMatchBibleHtmlJs`: **PASS**
    - `run1 = 55.87 ms` (JVM warm-up), `run2 = 23.92 ms` (~418.000 avatar/giây)
    - `10,000 / 10,000` seed khớp tuyệt đối demo JS (`avatars/compose/src/test/resources/js_golden_10000.tsv` trích xuất trực tiếp từ `AndroidCode-Avatar-Production-Bible.html`)
    - Độ đa dạng: `8.587` tổ hợp phân biệt trong 10.000 cấu hình thử nghiệm
  - `AvatarGeneratorTest.resolveCollision_probesNextFreeNumberWithoutDuplicatesOrNegativeModulo`: **PASS** (60/60 bot cùng palette & repo có cặp `(palette, number)` duy nhất, bao phủ wrap `99 → 12` và số cố định `< 12`)
  - `AvatarGeneratorTest.userOverrides_alwaysWinOverHash`: **PASS**
  - `AvatarGeneratorTest.staticMotionFrame_andAccessibility_matchSpec`: **PASS**
  - `EvolutionEngineTest` (3 bộ test): **PASS** (cấp 0..5 kiểm tra đồng thời XP + điều kiện, bụi/phai/ngủ đông >30 ngày, 5 huy chương giới hạn 3 hiển thị, cờ tắt tiến hoá)

### 5.2 Phân bổ dung lượng 440 WebP (`avatars/core-doi-hinh/export/webp/`)

| Kích thước | Số file | Tổng dung lượng | Trung bình / file | Chế độ nén |
|---:|---:|---:|---:|---|
| `16 px` | 70 (60 state + 10 glyph) | 38,9 KB | 0,56 KB | Lossless |
| `24 px` | 70 (60 state + 10 glyph) | 64,2 KB | 0,92 KB | Lossless |
| `32 px` | 60 | 80,5 KB | 1,34 KB | Lossless |
| `48 px` | 60 | 132,9 KB | 2,21 KB | Lossless |
| `96 px` | 60 | 209,6 KB | 3,49 KB | Quality 90 (alpha) |
| `192 px` | 60 | 438,1 KB | 7,30 KB | Quality 90 (alpha) |
| `512 px` | 60 | 1.245,0 KB | 20,75 KB | Quality 90 (alpha) |
| **Tổng** | **440** | **2.209,3 KB (2,157 MB)** | **5,02 KB** | **Đạt (< 3 MB)** |

---

## 6. Việc còn tồn & Đề xuất cho bước tiếp theo

1. **File nhị phân `.riv` (`doi-hinh.riv`):** Cần motion designer mở Rive Editor nhập các SVG thành phần từ `core-doi-hinh/src/` và dựng theo bản đặc tả `core-doi-hinh/riv/doi-hinh.rive-spec.md`. Trong thời gian chờ, ứng dụng chạy bản chính bằng `AvatarRenderer.kt` + `AvatarAnimations.kt` (Compose Canvas).
2. **Đo kiểm trên thiết bị Android thật:** Khi tích hợp module `avatars/compose/` vào app chính, chạy Android Studio Profiler trên danh sách cuộn 48dp, kiểm tra TalkBack và thử nhanh nhận diện 24dp với 5 người nội bộ.
3. **Đề xuất sang GĐ2 (chờ duyệt):** Sau khi duyệt GĐ1, triển khai tiếp 14 hạng mục manifest của GĐ2: 12 lớp SVG tiến hoá độc lập trong `core-doi-hinh/evolution/` (6 cấp, bụi, phai, 5 huy chương + xuất WebP 48/96/192), cảm biến con quay hồi chuyển (`Sensor.TYPE_GAME_ROTATION_VECTOR` lọc thông thấp ±4dp), haptic feedback (`CONFIRM`/`REJECT`/2 nhịp lên cấp), và bộ tài nguyên + contact sheet cho widget nhỏ 2×2 & vừa 4×2 trong `avatars/widgets/`.
