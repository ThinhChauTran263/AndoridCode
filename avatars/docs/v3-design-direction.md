# Kiến Trúc Kỹ Thuật & Lộ Trình Triển Khai AndroidCode Avatars v3

Tài liệu này đi kèm với `avatars/docs/v3-design-manifesto.md` ("Ấn Tín Nghệ Nhân — Artisan Seal & Aperture"), tập trung vào kiến trúc kỹ thuật, chứng minh định lượng việc khắc phục **4 điểm yếu của v2**, quy trình **kiểm thử trên thiết bị Android thật**, và lộ trình **tích hợp Rive `.riv` thật** thay thế trạng thái spec-only.

---

## 1. Kiến trúc SVG 3 Lớp của v3 (Tương thích cả Raster 16px–512px, Compose & Rive)

Mọi avatar v3 đều xuất từ một nguồn chân lý duy nhất (`viewBox="0 0 512 512"`, ràng buộc tuyệt đối trong vòng tròn cắt `R = 218px` để đạt G3 Crop = 0 pixel tràn):

1. **Lớp `prop` (Đạo cụ vai trò biên ngoài):** Gắn theo từng `member_id`. Có 2 độ dày nét: bản tiêu chuẩn (`stroke = 9u` cho 48px–512px) và bản `icon_mode` (`stroke = 16u` cho 16px–32px) nhằm giữ sắc cạnh khi thu nhỏ.
2. **Lớp `body` (Hình khối chất liệu của bộ):** 15 khung hình khối nguyên bản không đầu tròn (`vase`, `origami`, `lantern`, `lacquer`, `yarn`, `voxel`, `stamp`, `pcb`, `tactical`, `aero`, `crest`, `f1_wedge`, `capsule`, `seal_tablet`, `crystal`).
3. **Lớp `aperture` (Khẩu độ tín hiệu 7 trạng thái):** Khảm ở trung tâm khối, đổi hình học + góc xoay/dịch chuyển tư thế (`state_transform`) + huy hiệu ngoại vi góc trên phải/trái.

---

## 2. Khắc phục Triệt để 4 Điểm Yếu của v2 (Kèm Số liệu Đo Thực tế)

Tất cả số liệu dưới đây được sinh xác định từ `avatars/tools/v3/v3_prototype.py` (sử dụng nguyên công thức `diff_ratio` của `qa_v2.py`) và lưu tại `avatars/v3-preview/v3-prototype-metrics.json`.

### Điểm yếu 1: Phân biệt thành viên ở 16px trước đây phụ thuộc vào màu đầu
- **Giải pháp v3:** Mỗi thành viên sở hữu đạo cụ biên ngoài chiếm 15–25% chu vi. Ta bổ sung thước đo mới **`mono_silhouette_diff`** (tỉ lệ XOR pixel alpha khi tước bỏ hoàn toàn màu sắc).
- **Kết quả đo (45 cặp/bộ, 10 thành viên/bộ):**
  - `len-soi`: đơn sắc `@16px` min **7.8%** (mean **19.4%**); `@24px` min **8.5%** (mean **18.6%**); đầy đủ màu `@24px` min **7.9%** (mean **19.2%**).
  - `doi-hinh`: đơn sắc `@16px` min **7.4%** (mean **20.4%**); `@24px` min **8.6%** (mean **21.8%**); đầy đủ màu `@16px` min **12.5%**, `@24px` min **12.6%** (mean **31.7%**).
  - `gom-lam`: đơn sắc `@16px` min **7.9%** (mean **20.9%**); `@24px` min **7.1%** (mean **21.5%**); đầy đủ màu `@24px` min **8.3%** (mean **17.8%**).
- **Bằng chứng trực quan:** `avatars/v3-preview/v3-16px-silhouettes.png`.

### Điểm yếu 2: Biên an toàn khác biệt trạng thái ở 16px & 24px của `len-soi` và `doi-hinh` sát ngưỡng 15%
- **Giải pháp v3:** Mỗi trạng thái thay đổi đồng thời khẩu độ + tư thế (góc nghiêng/tỉ lệ/dịch trục Y) + huy hiệu góc + quầng nền nhẹ. Nâng mục tiêu nội bộ v3 từ 15% lên **≥ 22%** ở cả 16px và 24px.
- **Kết quả đo (toàn bộ 10 thành viên × 6 trạng thái = 60 phép đo/bộ):**
  - `len-soi`: `@16px` min **26.7%** (mean **42.3%**); `@24px` min **33.1%** (mean **50.8%**). Trường hợp yếu nhất v2 (`len-soi/cuu-bong/thinking`) nhảy vọt từ **16.2% → 38.7% @16px** và **17.1% → 53.1% @24px**.
  - `doi-hinh`: `@16px` min **27.8%** (mean **50.0%**); `@24px` min **35.4%** (mean **56.0%**). Trường hợp yếu nhất v2 (`doi-hinh/du-bi/sleeping`) nhảy vọt từ **16.2% → 29.4% @16px** và đạt **35.4% @24px**.
  - `gom-lam`: `@16px` min **22.2%** (mean **40.2%**); `@24px` min **35.7%** (mean **51.2%**).
- **Cổng kiểm định khác:** G3 Crop @512px = **0 px** tràn ngoài R=220; G7 Disabled `max_chroma` = **0** (≤12), `max_alpha` = **133** (≤150).
- **Bằng chứng trực quan:** `avatars/v3-preview/v3-states-16-24.png`.

---

### Điểm yếu 3: Chưa kiểm chứng trên thiết bị Android thật — Quy trình Device Verification Protocol

Trước khi merge v3 vào `main` hoặc phát hành lên người dùng, bắt buộc chạy bảng kiểm chứng trên máy thật (ví dụ Xiaomi Mi 10S AMOLED 392dpi / Pixel xxhdpi 420dpi / Samsung xxxhdpi 560dpi):

1. **Ma trận màn hình & mật độ điểm ảnh:**
   - **Tấm nền:** 1 thiết bị **OLED/AMOLED** (kiểm tra hiện tượng black smearing và viền tối trên `#0E1116`) + 1 thiết bị **LCD IPS** (kiểm tra độ tương phản trên `#FAF9F5`).
   - **Mật độ:** `xxhdpi` (3.0x) và `xxxhdpi` (4.0x), test thêm chế độ Font Scale 1.0x và 1.3x.
2. **4 kích thước Compose bắt buộc (`AvatarShowcaseScreen` + danh sách chat thật):**
   - `16.dp` (badge cạnh tên bot trong tin nhắn / thanh trạng thái nhỏ)
   - `24.dp` (danh sách sidebar Bots)
   - `48.dp` (header cuộc trò chuyện)
   - `96.dp` (thẻ chọn skin / màn hình hồ sơ bot)
3. **Tiêu chí nghiệm thu chụp màn hình (Screenshot Acceptance Criteria):**
   - **Đọc được hình khối & đạo cụ ở `16.dp`:** Mắt thường ở khoảng cách cầm máy 30cm phân biệt được ít nhất 8/10 thành viên trong `len-soi`, `doi-hinh`, `gom-lam` mà không cần đọc nhãn chữ.
   - **Không chìm viền trên OLED Dark (`#0E1116`):** Các bộ tối màu (`son-mai`, `quan-su`, `dua-xe`, `co`) vẫn giữ rõ viền ngoài nhờ đường viền vàng/sáng hoặc tương phản cạnh ≥ 1.9:1.
   - **Không nhòe subpixel khi chuyển trạng thái:** Chụp màn hình 7 trạng thái ở `24.dp` trên cả Light `#FAF9F5` và Dark `#0E1116`; xác nhận không bị cắt xén vòng tròn (clipping) khi bot nghiêng `-10°` / `+9°`.
   - **Hiệu năng khung hình:** Cuộn danh sách 56 bộ ở 60fps/90fps không drop frame (>16.6ms) trên máy tầm trung (kiểm tra bằng `adb shell dumpsys gfxinfo <pkg> framestats`).

---

### Điểm yếu 4: Rive hiện mới ở mức spec-only — Lộ trình Tích hợp Rive `.riv` Thực Chiến

Để chuyển từ trạng thái "spec-only" sang runtime Rive thực sự trên Android mà vẫn giữ Compose làm fallback an toàn:

#### Bước 1: Quy chuẩn xuất SVG lớp sang Rive Editor
- Xuất mỗi bộ v3 thành SVG phân nhóm rõ tên node (`#prop`, `#body`, `#aperture_plate`, `#aperture_glyph`, `#status_badge`) trên artboard chuẩn `512x512`, tâm xoay (pivot) đặt tại `(256, 256)`.
- Nhập vào Rive Editor theo cấu trúc **1 file `.riv` cho mỗi họ hình khối (15 artboard chính)**, dùng **Solo / Nested Artboard** cho 10 đạo cụ thành viên (`memberIndex: Number 0..9`) để giảm dung lượng APK (<40KB/họ, tổng 15 họ <600KB).

#### Bước 2: Hợp đồng State Machine (`BotV3StateMachine`)
Mọi file `.riv` bắt buộc khai báo đúng 4 input sau:
- `botState` (*Number*, `0=idle, 1=thinking, 2=working, 3=success, 4=error, 5=sleeping, 6=disabled`): điều khiển chuyển đổi hình thái khẩu độ, góc nghiêng cơ học và huy hiệu góc (thời gian chuyển 180–260ms, easing spring nhẹ).
- `energy` (*Number*, `0.0..1.0`): điều khiển biên độ nhịp thở sinh học (breathing scale 1.00–1.025 chu kỳ 3.2s khi `idle`, tăng nhịp xung khi `working` hoặc khi đang có voice chat).
- `themeId` (*Number*, `0..55`): kích hoạt bảng màu/skin tương ứng trong Rive Data Binding (hoặc ViewModel properties).
- `memberId` (*Number*, `0..9`): bật đúng đạo cụ vai trò trong nhóm Solo.

#### Bước 3: Tích hợp Gradle & Compose Wrapper (`BotV3RiveAvatar.kt`)
- Thêm dependency: `implementation("app.rive:rive-android:9.12.2")` (khởi tạo `Rive.init(applicationContext)` trong `Application.onCreate()`).
- Viết Composable `BotV3Avatar(spec, state, sizeDp)` theo chiến lược **Hybrid Progressive Enhancement**:
  - Với `sizeDp <= 24.dp` (danh sách dày đặc): dùng **Vector/WebP icon-master tĩnh** hoặc Compose nhẹ để đạt 0ms khởi tạo và không tốn bề mặt OpenGL/Skia texture.
  - Với `sizeDp >= 48.dp` (header, màn hình voice chat, showcase): nạp `RiveAnimationView` qua `AndroidView`, ánh xạ `botState` / `energy` / `memberId` trực tiếp vào `BotV3StateMachine`.
  - **Graceful Fallback:** Bọc trong `runCatching` + kiểm tra tồn tại asset `.riv` trong `res/raw/`; nếu thiếu file `.riv` của một bộ chưa đóng gói hoặc thiết bị lỗi GPU/ABI, tự động rơi về `BotV3ComposeRenderer` (vẽ cùng path hình khối & khẩu độ v3 bằng Compose `Canvas`) nên ứng dụng không bao giờ crash hay hiện khung trống.

---

## 3. Kế hoạch Triển khai Tiếp theo (Sau khi Người dùng Duyệt Nhánh v3)

1. **Giai đoạn A (Đã hoàn tất trên nhánh `avatars-v3-masterpiece`):** Tuyên ngôn thiết kế, 5 nguyên tắc, đặc tả 15 bộ + 2 bộ yếu nhất + bộ mẫu `Gốm Lam`, công cụ dựng mẫu `v3_prototype.py`, 3 bảng preview trực quan và bộ đo định lượng QA.
2. **Giai đoạn B (Mở rộng 15 bộ cốt lõi):** Sinh trọn bộ 150 thành viên × 7 trạng thái × 7 kích thước (16–512px) và chạy trọn vẹn cổng G1–G10.
3. **Giai đoạn C (Mở rộng đủ 56 bộ + Compose/Rive):** Nâng cấp 41 bộ còn lại, dựng `BotV3Avatar.kt` + 3 file `.riv` thí điểm (`gom-lam.riv`, `len-soi.riv`, `doi-hinh.riv`), và chạy Device Verification Protocol trên máy Android thật trước khi đề xuất merge vào `main`.
