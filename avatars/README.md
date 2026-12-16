# AndroidCode Avatars

Hệ thống sản xuất và chạy runtime avatar bot cho **AndroidCode** (lõi tham số **Đội Hình**, tiến hoá 6 cấp, 55 bộ skin + nội bộ, hoạt ảnh 60fps ở cả SVG, Animated WebP và Jetpack Compose + Glance).

## Xem sản phẩm trực tiếp (56 bộ × 54 biểu cảm 60fps)

Mở trực tiếp [gallery.html](./gallery.html) (hoặc mở thẳng một bộ bằng `?set=<slug>`, vd `gallery.html?set=roi-nuoc`) bằng Chrome / Edge / Firefox:
- **Hero Stage 60fps spring-physics**: chọc tương tác (`↻ Xoay`, `⤴ Nảy`, `✓ Gật`, `✨ Nháy`), **nhìn theo con trỏ 2.5D**, **kịch bản chạy thử 20 bước như bot đang làm việc**, Evolution Lv.0–Lv.5, Dust 0–2, Disabled 40%, Reduce Motion và 12 bảng màu nhấn Sáng/Tối.
- **Đầy đủ 54 biểu cảm cho từng bộ (trong cả 56 bộ)**:
  1. **17 Trạng thái làm việc** (`idle`, `listening`, `thinking`, `streaming`, `searching`, `reading`, `working`, `coding`, `running`, `computing`, `controlling`, `waiting`, `blocked`, `finished`, `failed`, `sleeping`, `waking`).
  2. **17 Cảm xúc / Phản ứng** (`happy`, `excited`, `laughing`, `proud`, `curious`, `playful`, `shy`, `surprised`, `suspicious`, `angry`, `confused`, `sad`, `drowsy`, `bored`, `scared`, `celebrate`, `approving`).
  3. **14 Hình biến thân Morph** (`dots`, `orbit`, `radar`, `progress`, `spawning`, `loading`, `dictating`, `sending`, `receiving`, `uploading`, `writing`, `alerting`, `bouncing`, `powering-down`).
  4. **6 Sản phẩm & Trình diễn** (`humming`, `notifying`, `dragging`, `logo`, `showcase`, `turntable`).
- **Đổi nhanh 56 bộ & 10 thành viên trong mỗi bộ** + bảng 24 clip, bảng hằng số thời gian và nút **Sao chép JSON** chuẩn khớp 1-1 với `avatars/tokens/motion-expressions.json` và `avatars/compose/.../AvatarExpressions.kt`.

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
