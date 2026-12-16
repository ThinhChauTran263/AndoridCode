# AndroidCode Avatars

Hệ thống sản xuất và chạy runtime avatar bot cho **AndroidCode** (lõi tham số **Đội Hình**, tiến hoá, skin, module Jetpack Compose + Glance độc lập).

## Cấu trúc thư mục

```text
avatars/
├── PLAN.md                      # Kế hoạch và quy ước kỹ thuật cho 4 giai đoạn
├── README.md                    # Tài liệu này
├── tokens/                      # Design tokens màu sắc light/dark và 16 bảng màu Đội Hình
│   ├── colors-light.json
│   ├── colors-dark.json
│   └── palettes-doi-hinh.json
├── core-doi-hinh/               # Hệ lõi Đội Hình (GĐ1 + GĐ2)
│   ├── src/                     # SVG thành phần (figure_*, jersey_pattern_*, accessory_*, base.svg)
│   │   └── doi-hinh/            # SVG hoàn chỉnh cho 10 thành viên × 6 trạng thái + 10 glyph
│   ├── evolution/               # Lớp SVG tiến hoá (GĐ2)
│   ├── riv/                     # Đặc tả Rive state machine (doi-hinh.rive-spec.md)
│   └── export/webp/             # WebP fallback đủ cỡ (avatar_doi-hinh_<variant>_<state>_<size>.webp)
├── skins/                       # Skin Free (9), Premium (14), Seasonal (23) — GĐ3 & GĐ4
│   ├── free/
│   ├── premium/
│   └── seasonal/
├── internal-only/               # 9 bộ fan-inspired CHỈ DÙNG NỘI BỘ (không đóng gói release)
├── widgets/                     # Tài nguyên widget màn hình chính (2×2 nhỏ, 4×2 vừa)
├── compose/                     # Module Android/Kotlin/Compose độc lập, có thể chép thẳng vào app
├── tools/                       # Script dựng lại toàn bộ asset và kiểm định QA tự động
└── qa/                          # Contact sheets (sáng/tối/silhouette) và báo cáo report-GDx.md
```

## Dựng lại toàn bộ asset bằng 1 lệnh

```powershell
python avatars/tools/build_avatars.py --phase 1
```

## Chạy kiểm thử Kotlin (10.000 seed tất định + khớp demo JS)

```powershell
Set-Location avatars/compose
.\gradlew.bat testDebugUnitTest
```

## Bản quyền

- Toàn bộ asset là vector nguyên bản vẽ bằng code, không dùng ảnh AI hay trace pixel.
- Không logo CLB, nhà tài trợ, hãng thể thao, cờ quốc gia, người thật hay chữ giả.
- Các bộ có `ip_flag = chi-dung-noi-bo` nằm tách biệt trong `internal-only/` và không bao giờ đưa vào bản build phát hành.
