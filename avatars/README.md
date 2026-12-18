# AndroidCode Avatars — v2 (khung xương chung)

Avatar bot cho **AndroidCode**: 1 khung xương "bot bi lắc" dùng chung cho **56 bộ / 564 thành viên**
(Đội Hình là bộ chính + 46 skin phát hành + 9 bộ chỉ dùng nội bộ). Mọi bộ có cùng hình dáng: đầu bo tròn, kính tối,
2 mắt phát sáng, áo đấu, cần gạt bi lắc. Mỗi skin chỉ khác **bảng 2–3 màu, chất liệu, mũ/phụ kiện đầu và hoạ tiết áo**.

## Xem nhanh
- [gallery.html](./gallery.html): cả 56 bộ, đổi trạng thái (idle/thinking/working/success/error/sleeping/disabled), cỡ 16–96 px, nền sáng/tối.
- [qa/compare-16-24.html](./qa/compare-16-24.html): so sánh 16/24 px với mẫu phong cách Grok (blob + 2 mắt, vẽ lại).
- [qa/report-v2.md](./qa/report-v2.md): kết quả 8 cổng QA tự động.

## Quy tắc thiết kế v2
- Đội Hình là bộ chính: thân bi lắc đặc, kính tối, 2 mắt phát sáng, chiếm ~80 % khung. Không có vòng trạng thái mặc định; chỉ có chấm góc khi thinking/working.
- 2 master: thường (≥ 32 px) và **optical-sm** (≤ 24 px: đầu/mắt to hơn, bỏ chi tiết nhỏ).
- Mỗi trạng thái đổi mặt và/hoặc tư thế. QA bắt buộc khác idle ≥ 15 % điểm ảnh ở 24 px.
- Màu phẳng, không gradient; màu đầu luôn ≥ 1.9:1 trên `#FAF9F5` và `#0E1116`.
- Mọi thứ nằm trong vòng crop Ø440 px; có bản `disabled` (xám, 55 % alpha).
- Chuyển động trên Compose: thở, chớp mắt, liếc theo nghiêng máy, phản ứng khi chạm; vòng lặp 1.2 s, chuyển trạng thái 240 ms, tôn trọng Reduce Motion.

## Cấu trúc
```text
avatars/
├── gallery.html                    # gallery v2
├── core-doi-hinh/                  # bộ chính Đội Hình (src/ SVG, optical-sm/, evolution/, riv/, export/webp, export/webp-animated)
├── skins/{free,premium,seasonal}/<set>/   # 46 skin phát hành, cùng cấu trúc
├── internal-only/<set>/            # 9 bộ NỘI BỘ — không bao giờ đóng gói release
├── widgets/                        # widget nhỏ/vừa
├── tokens/                         # màu, bảng màu + v2-skins.json, v2-members.json, v2-release-sets.json
├── compose/                        # module Compose: BotAvatar -> v2/BotV2Avatar (vẽ vector, không cần WebP)
├── tools/
│   ├── build_avatars.py            # 1 lệnh dựng lại + QA
│   ├── v2/                         # botv2.py (khung xương), skins_v2.py (56 bộ), build_v2.py, qa_v2.py, gen_kotlin.py, docs_v2.py
│   ├── export_actor_sprites.py     # sprite actor 256 px, tạo khi cần (không commit)
│   ├── export_android_bundle.py    # gói asset release cho Android (+ chặn rò rỉ bộ nội bộ, ngân sách < 3 MB)
│   └── legacy-v1/                  # generator v1 để tham khảo
└── qa/                             # report-v2.md, qa-v2-metrics.json, trang so sánh, before/after; qa/legacy-v1/ = báo cáo cũ
```

Tên file xuất: `avatar_<set>_<variant>_<state>_<size>.webp`, 7 cỡ (16, 24, 32, 48, 96, 192, 512) × 7 trạng thái (6 + disabled).
Animated WebP: `avatar_<set>_<variant>_<state>_192_anim.webp` (12 khung × 100 ms) cho Đội Hình và thành viên đại diện của mỗi bộ.

## Dựng lại
```powershell
pip install cairosvg pillow
python avatars/tools/build_avatars.py              # SVG + WebP + animated + Kotlin data + docs + QA (exit 1 nếu QA lỗi)
python avatars/tools/build_avatars.py --qa-only    # chỉ chạy QA
python avatars/tools/export_android_bundle.py      # gói release (tự tạo actor sprites nếu thiếu)
```

## Kiểm thử Kotlin
```powershell
Set-Location avatars/compose
.\gradlew.bat testDebugUnitTest
```

## Bản quyền
- Mọi asset là vector tự vẽ bằng code. Không có logo CLB, huy hiệu, nhà tài trợ, cờ hay tên người thật.
- Các bộ `ip_flag = chi-dung-noi-bo` chỉ nằm trong `internal-only/`, bị loại ở `SkinRegistry.RELEASE_SKINS`, ở `export_android_bundle.py` và ở cổng QA G8.
