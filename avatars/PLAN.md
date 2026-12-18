# AndroidCode Avatar Production Plan (`avatars/PLAN.md`)

> Tài liệu triển khai thực tế hệ thống avatar bot cho **AndroidCode** theo `AndroidCode-Avatar-Production-Bible.md`, `avatar-manifest.csv` (970 hạng mục), và `AndroidCode-Avatar-Production-Bible.html`.
>
> **Nguyên tắc cách ly dự án:** Toàn bộ asset vector, code Kotlin/Compose độc lập, script build và báo cáo QA nằm gọn trong thư mục `avatars/` (ngoài ra chỉ cập nhật cột `status` trong `avatar-manifest.csv`), không sửa đổi `android/`, `rust/`, `web-ui/` hay các file thiết kế gốc.

---

## 1. Hiểu biết từ Nguồn Sự Thật

### 1.1 Kiến trúc tổng thể
- **56 bộ avatar** tổng cộng (970 dòng manifest):
  - **1 hệ lõi tham số:** **Đội Hình** (`bong-da` trong manifest, slug xuất `doi-hinh`) — tượng cầu thủ bàn bi-lắc đầu trứng không mặt đứng trên đế tròn. Mọi bot mới được sinh tất định từ seed của cấu hình bot (`role`, `system_prompt_hash`, `repo_id`, `bot_id`).
  - **55 bộ skin** phủ lên cùng bộ tham số lõi (`figure`, `paletteIndex`, `pattern`, `number`, `evolution`, `state`):
    - **Free (9 bộ):** `h-ascii`, `gom-lam`, `giay-xep`, `den-long`, `mach-sang`, `the-thao`, `thoi-tiet`, `thi-nghiem`, `ban-ve`.
    - **Premium (14 bộ):** `h-mask`, `h-keycap`, `a-patch`, `a-nvg`, `son-mai`, `khoi-voxel`, `tem-thu`, `vu-tru`, `vo-thuat`, `co`, `tham-tu`, `thuy-dinh`, `dnd`, `am-thuc`.
    - **Theo mùa / sự kiện (32 bộ):** 23 bộ gốc/lưu ý thương hiệu + **9 bộ fan-inspired** (`ip_flag = chi-dung-noi-bo`: `mu-quy-do`, `mu-huy-hieu`, `mu-chuong-trinh`, `w-chibi`, `w-grimoire`, `w-objects`, `s-vinyl`, `s-comic`, `s-emblem`) bắt buộc đặt riêng trong `avatars/internal-only/` và không đưa vào bản phát hành.

### 1.2 Thuật toán sinh tất định (bắt buộc khớp 100% với JS trong Bible HTML)
- Hash chuỗi `lower(trim(role)) + "|" + system_prompt_hash + "|" + repo_id + "|" + bot_id` bằng **FNV-1a 64-bit** (`offset = 0xCBF29CE484222325`, `prime = 0x100000001B3`, UTF-8 bytes).
- Tách lát bit bằng **SplitMix64** (`+ 0x9E3779B97F4A7C15`, `^>>30 * 0xBF58476D1CE4E5B9`, `^>>27 * 0x94D049BB133111EB`, `^>>31`): `h1 = mix(seed)`, `h2 = mix(h1)`, `h3 = mix(h2)`, `h4 = mix(h3)`.
- Ánh xạ thứ tự từ khóa `ROLE_TABLE` (13 nhóm vai trò, đúng thứ tự như demo JS), fallback `FREE_FIGURES[(h1 % 8u)]`.
- `palette = h1 % 16`, `pattern = Pattern[h2 % 6]`, `number = role fixed hoặc 12 + (h3 % 88)`, `accessory = role fixed hoặc Accessory[h4 % 6]`, `base = fnv1a64(repo_id) % 8`, `captain = (figure == DOI_TRUONG)`.
- Chống trùng trong cùng workspace (`resolveCollision`): dò số áo kế tiếp trong dải tự do `12..99` cho cặp `(effectivePalette, number)` đã tồn tại trong `takenInWorkspace`, có bảo vệ vòng lặp (tránh toán tử `%` âm của Kotlin khi số cố định `< 12`).
- Ghi đè người dùng (`paletteOverride`, `numberOverride`, `accessoryOverride`, `avatarSeed`) luôn thắng hash.

### 1.3 Quy chuẩn hình học, vẽ vector và QA
- **Master SVG:** `512 × 512`, vùng an toàn `48 px` (`[48..464]`), nội dung chính nằm gọn trong vòng tròn crop đường kính `440 px` (tâm `(256, 256)`, bán kính `220 px`), đế đặt tại `y ≈ 440` (tính toán hình học: tâm đế `cy = 438, rx = 104, ry = 20` để toàn bộ mép đế có khoảng cách tới tâm `≤ 210 px < 220 px` và `y_max = 458 ≤ 464`). Glow/aura cho phép tràn tới `16 px` cách mép.
- **Thuần vector:** Không ảnh raster nhúng (`<image>`), không `<text>` sống (toàn bộ chữ số áo 0–9 và ký hiệu trạng thái `zzz`/`!` vẽ bằng `<path>`), không `<filter>` không chuẩn.
- **Tên layer chuẩn:** `base`, `body`, `jersey`, `pattern`, `number`, `accessory`, `detail`, `evo-*`.
- **Tương phản & cỡ nhỏ:** Tương phản ≥ 3:1 trên cả `#FAF9F5` (sáng) và `#0E1116` (tối); số áo tương phản ≥ 4.5:1 với nền áo; glyph 16/24dp đọc rõ; silhouette nhận ra khi tô đen.
- **6 trạng thái:** `idle`, `thinking`, `working`, `success`, `error`, `sleeping` (+ `disabled` = sleeping tĩnh 40% opacity; tôn trọng `ANIMATOR_DURATION_SCALE == 0`).
- **Rive:** Do không sinh file nhị phân `.riv` bằng code, bản hoạt ảnh chạy chính được cài đặt đầy đủ trong `AvatarAnimations.kt` (Jetpack Compose) kèm đặc tả đầy đủ `riv/<set>.rive-spec.md` cho motion designer dựng trong Rive.

---

## 2. Kế hoạch 4 giai đoạn

### Giai đoạn 1 (GĐ1) — Hệ lõi Đội Hình + 6 trạng thái (72 dòng manifest) — **ĐANG TRIỂN KHAI**
- **Lô 1.0 (Nền tảng & Token):**
  - Tạo cấu trúc `avatars/`, `PLAN.md`, `README.md`, `tokens/{colors-light.json, colors-dark.json, palettes-doi-hinh.json}`.
  - Xây dựng bộ SVG thành phần tái sử dụng trong `core-doi-hinh/src/`: `base.svg`, 14 `figure_*.svg`, 6 `jersey_pattern_*.svg`, 7 `accessory_*.svg`, bảng đường dẫn vector chữ số `0–9`.
- **Lô 1.1–1.2 (5 thành viên đầu × 6 trạng thái + 5 glyph):**
  - `thu-mon`, `trung-ve`, `hau-ve-canh`, `tien-ve-kien-thiet`, `tien-ve-canh` (30 state SVG + 5 glyph SVG).
  - Render kiểm tra bằng `resvg` (16/24/48/192 trên sáng & tối + silhouette đen), ghép contact sheet vào `qa/`, tự kiểm tra và sửa lỗi.
- **Lô 1.3–1.4 (5 thành viên sau × 6 trạng thái + 5 glyph + Rive spec):**
  - `tien-dao`, `doi-truong`, `du-bi`, `trong-tai`, `huan-luyen-vien` (30 state SVG + 5 glyph SVG).
  - Viết `core-doi-hinh/riv/doi-hinh.rive-spec.md` (artboard, layer, state machine `AvatarSM`, 6 inputs, timeline 6 trạng thái + evolution).
- **Lô 1.5 (Module Kotlin/Compose độc lập + Kiểm thử tất định 10.000 seed):**
  - `avatars/compose/`: dự án Android library Gradle độc lập với `AvatarSpec.kt`, `AvatarGenerator.kt`, `EvolutionEngine.kt`, `AvatarRenderer.kt`, `AvatarAnimations.kt`, `AvatarWidget.kt` và bộ unit test.
  - Chạy thực tế `./gradlew testDebugUnitTest`: xác nhận 10.000 seed tất định 2 lần chạy + khớp 100% đầu ra với demo JS trích xuất từ `AndroidCode-Avatar-Production-Bible.html` + kiểm thử `resolveCollision` và `computeEvolution`.
- **Lô 1.6 (Pipeline build, xuất 440 WebP, cập nhật manifest & QA GĐ1):**
  - Script `avatars/tools/build_avatars.py` chạy một lệnh dựng lại toàn bộ SVG, WebP 7 cỡ (`16, 24, 32, 48, 96, 192, 512` cho 60 state = 420 file) + glyph 2 cỡ (`16, 24` cho 10 glyph = 20 file) → tổng **440 WebP** (`< 3 MB`), kèm kiểm tra QA tự động.
  - Cập nhật 72 dòng GĐ1 trong `avatar-manifest.csv` (`concept-ai` → `vector` → `animated` → `qa-pass`).
  - Chạy đầy đủ Checklist 8.2 và Bảng nghiệm thu 8.3, xuất `avatars/qa/report-GD1.md` và **DỪNG LẠI** chờ duyệt trước khi sang GĐ2.

### Giai đoạn 2 (GĐ2) — Tiến hoá, Cảm biến, Haptic & Widget (14 dòng manifest)
- Vẽ 12 lớp vector tiến hoá (`core-doi-hinh/evolution/`): `evo-l1-tap-su`..`evo-l5-huyen-thoai-vang`, `evo-dust`, `evo-faded`, `evo-medal-{bug,release,review,night,streak}` — bảo đảm chồng lên cả 6 trạng thái và không che số áo.
- Xuất WebP lớp tiến hoá (48/96/192) và mock/asset widget nhỏ (2×2) & vừa (4×2) trong `avatars/widgets/`.
- Hoàn thiện parallax gyroscope (`TYPE_GAME_ROTATION_VECTOR`, lọc thông thấp, ±4dp ở ≥ 96dp), haptic feedback (`CONFIRM`/`REJECT`), animation phủi bụi 800ms, Glance widget.
- Cập nhật 14 dòng manifest, báo cáo `qa/report-GD2.md`, dừng duyệt.

### Giai đoạn 3 (GĐ3) — 9 Skin Free + 14 Skin Premium (368 dòng manifest)
- Sản xuất theo lô từng bộ skin (23 bộ): mỗi bộ gồm toàn bộ thành viên (`idle`), 5 trạng thái còn lại cho thành viên đại diện, `riv/<set>.rive-spec.md`, ánh xạ tham số từ hệ lõi, contact sheet QA, xuất WebP 7 cỡ.
- Cập nhật 368 dòng manifest, báo cáo `qa/report-GD3.md`, dừng duyệt.

### Giai đoạn 4 (GĐ4) — 32 Skin Theo mùa / Sự kiện (516 dòng manifest)
- 23 bộ gốc/lưu ý thương hiệu vào `skins/seasonal/<set>/` (tuân thủ nghiêm ngặt guard `G-BASE`, `G-ARMY`).
- 9 bộ `ip_flag = chi-dung-noi-bo` đặt tách biệt trong `avatars/internal-only/<set>/`, gắn nhãn rõ ràng không đóng gói release, không dùng tên thương hiệu/logo/nhân vật thật (`G-MU`, `G-HERO`, `G-WIZ`).
- Cập nhật 516 dòng manifest, báo cáo `qa/report-GD4.md`, hoàn tất tổng thể.

---

## 3. Quyết định kỹ thuật ghi nhận trước khi làm
1. **Công cụ render vector:** Dùng `resvg` (qua `resvg-py` 0.5.0, động cơ Rust chuẩn SVG) kết hợp `Pillow` để xuất PNG kiểm thử, ghép contact sheet và xuất WebP lossless/quality 92 có kênh alpha.
2. **Đường dẫn số áo (`number`):** Toàn bộ chữ số `0–9` được thiết kế thành bộ `<path>` nét dày hình học (tỉ lệ cao ≥ 40% chiều cao áo, có viền tương phản tự động theo độ sáng nền áo) dùng chung cho cả SVG tĩnh và `AvatarRenderer.kt` trên Jetpack Compose Canvas — không phụ thuộc font hệ thống hay font ngoài.
3. **Điều kiện tiến hoá `computeEvolution`:** Kiểm tra từng cấp từ 5 xuống 0 với điều kiện **đồng thời** đạt XP và mốc thành tích của cấp đó (đúng mục 4.1 "Cấp chỉ tăng khi đạt cả XP lẫn điều kiện"), nhờ đó bot chuyên biệt (ví dụ Planner không trực tiếp sửa bug) vẫn có thể tiến lên cấp 4–5 khi đạt XP và streak mà không bị kẹt ở cấp 2.
4. **An toàn Git:** Mọi commit chỉ stage `avatars/` và `avatar-manifest.csv` với format `avatars: <set> <giai đoạn>`, tuyệt đối không động tới các thay đổi đang dở trong `android/`, `rust/`, `web-ui/`.


## v2 — khung xương chung (12/2026)
- Thay minh hoạ riêng từng bộ bằng 1 khung xương bot bi lắc cho cả 56 bộ; skin = màu/chất liệu/mũ/hoạ tiết.
- Đã xong: master thường + optical-sm, 7 trạng thái (có disabled), 8 cổng QA tự động (`tools/v2/qa_v2.py`), Compose `BotV2Avatar`
  (thở/chớp/liếc/chạm, Reduce Motion), actor sprites tạo khi cần, đặc tả Rive v2 cho mọi bộ.
- Còn lại: chạy `gradlew testDebugUnitTest` + xem trên máy thật; làm file .riv thật từ đặc tả nếu muốn dùng Rive.
