# AndroidCode Avatars

Hệ thống sản xuất và chạy runtime avatar bot cho **AndroidCode** (lõi tham số **Đội Hình**, tiến hoá 6 cấp, 55 bộ skin + nội bộ, hoạt ảnh 60fps ở cả SVG, Animated WebP và Jetpack Compose + Glance).

## Xem sản phẩm trực tiếp (56 thế giới nguyên bản × 54 biểu cảm 60fps)

Mở trực tiếp [gallery.html](./gallery.html) (hoặc mở thẳng một bộ bằng `?set=<slug>`, vd `gallery.html?set=mach-sang`, `gallery.html?set=den-long`, `gallery.html?set=roi-nuoc`) bằng Chrome / Edge / Firefox:
- **Multi-Layer SVG Puppeteer (614 SVG vector đa lớp thật)**: giữ nguyên **100% tạo hình gốc** của từng bộ (tượng Đội Hình, Gốm Lam, Giấy Xếp, Đèn Lồng, Mạch Sáng, Sứ Mệnh, Thủy Đình, Phím Cơ, Mecha…), rig sống độc lập từng lớp `#base / #body-jersey-pattern-number / #accessory / #detail` theo vật lý riêng từng thế giới (`tabletop`, `pendulum`, `keycap`, `hover`, `water`) + hiệu ứng hạt chất liệu (hơi ấm, đốm lửa đèn lồng, sóng ao sen, sóng RGB phím cơ, tia lửa neon, bọt khí, pháo giấy).
- **AndroidCode Mobile Agent Runtime Simulator**: giả lập trực tiếp phiên lập trình 20 bước có log terminal, xem đồng thời đa cỡ `16dp / 24dp / 36dp / 48dp`, đổi đủ **10 thành viên nguyên bản** trong mỗi bộ, Evolution `Lv.0–Lv.5`, Dust `0–2`, Disabled `40%`, Reduce Motion và Sáng (`#FAF9F5`) / Tối (`#0E1116`).
- **Đầy đủ 54 biểu cảm & chỉ báo cho cả 56 bộ**: 17 trạng thái lập trình + 17 cảm xúc ngôn ngữ cơ thể + 14 chỉ báo tác vụ gọn (giữ nguyên bot thật bên trong khung chỉ báo) + 6 chế độ trình diễn, đồng bộ 1-1 với `avatars/tokens/motion-expressions.json` và `avatars/compose/.../LivingBotRenderer.kt`.

## Cấu trúc thư mục

```text
avatars/
├── gallery.html                 # Studio xem trực tiếp toàn bộ 56 bộ (animation 60fps)
├── PLAN.md                      # Kế hoạch và quy ước kỹ thuật cho 4 giai đoạn
├── README.md                    # Tài liệu này
├── tokens/                      # Design tokens màu sắc light/dark và 16 bảng màu Đội Hình
│   ├── colors-light.json
│   ├── colors-dark.json
│   └── palettes-doi-hinh.json
├── core-doi-hinh/               # Hệ lõi Đội Hình (GĐ1 + GĐ2)
│   ├── src/                     # SVG thành phần (figure_*, jersey_pattern_*, accessory_*, base.svg)
│   │   └── doi-hinh/            # SVG hoàn chỉnh cho 10 thành viên × 6 trạng thái + 10 glyph (có CSS @keyframes 60fps)
│   ├── evolution/               # 12 lớp SVG tiến hoá (GĐ2)
│   ├── riv/                     # Đặc tả Rive state machine (doi-hinh.rive-spec.md)
│   └── export/
│       ├── webp/                # 440 WebP tĩnh đủ 7 cỡ (16..512px)
│       └── webp-animated/       # 60 Animated WebP đa khung hình lặp vô hạn (10 thành viên × 6 trạng thái, 192px)
├── skins/                       # 46 Skin phát hành: Free (9), Premium (14), Seasonal (23)
│   ├── free/<set>/              # src/ (SVG 60fps), riv/, export/webp/ (7 cỡ), export/webp-animated/ (6 trạng thái)
│   ├── premium/<set>/
│   └── seasonal/<set>/
├── internal-only/               # 9 bộ fan-inspired CHỈ DÙNG NỘI BỘ (tuyệt đối không đóng gói release)
├── widgets/                     # 7 tài nguyên widget màn hình chính (2×2 nhỏ, 4×2 vừa)
├── compose/                     # Module Android/Kotlin/Compose độc lập (BotAvatar, DoiHinhCanvas, SkinAvatar, AvatarShowcaseScreen, AvatarAnimations, Glance)
├── tools/                       # Script dựng lại toàn bộ asset, xuất Animated WebP, build gallery và QA
└── qa/                          # Contact sheets (sáng/tối/silhouette) và báo cáo report-GD1..GD4.md
```

## Dựng lại toàn bộ asset bằng 1 lệnh

```powershell
# Dựng đủ 4 giai đoạn: 949 SVG 60fps + 6.279 WebP tĩnh + 390 Animated WebP + QA + gallery.html
python avatars/tools/build_avatars.py --phase all

# Hoặc chỉ xuất lại 949 SVG động + 390 Animated WebP:
python avatars/tools/export_animations.py
```

## Chạy kiểm thử Kotlin (10.000 seed tất định + khớp demo JS + SkinRegistry)

```powershell
Set-Location avatars/compose
.\gradlew.bat testDebugUnitTest
```

## Bản quyền

- Toàn bộ asset là vector nguyên bản vẽ bằng code, không dùng ảnh AI hay trace pixel.
- Không logo CLB, nhà tài trợ, hãng thể thao, cờ quốc gia, người thật hay chữ giả.
- Các bộ có `ip_flag = chi-dung-noi-bo` nằm tách biệt trong `internal-only/` và bị chặn tuyệt đối ở `SkinRegistry.RELEASE_SKINS`.
