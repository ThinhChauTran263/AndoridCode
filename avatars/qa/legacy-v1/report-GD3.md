# Báo cáo QA — Giai đoạn 3 (GĐ3): 9 Skin Free + 14 Skin Premium

- **Ngày kiểm định:** 16/12/2026
- **Phạm vi:** 23 bộ skin (9 Free + 14 Premium) = **368 dòng manifest** (`345` biến thể avatar × 7 cỡ = **2.415 WebP** + `23` đặc tả Rive `.rive-spec.md`) + `SkinRegistry.kt` ánh xạ tham số từ hệ lõi Đội Hình sang toàn bộ skin phát hành công khai.
- **Kết luận tổng thể:** **ĐẠT (345/345 avatar `qa-pass`, 23/23 đặc tả Rive `rive-spec-ready`, 0 lỗi QA).**

---

## 1. Tiến độ Manifest GĐ3 (`avatar-manifest.csv`)

| Tầng | Số bộ | Hạng mục avatar | Đặc tả Rive | Tổng dòng manifest | Tổng WebP (7 cỡ) | Dung lượng WebP |
|---|---:|---:|---:|---:|---:|---:|
| Free | 9 | 135 (`qa-pass`) | 9 (`rive-spec-ready`) | 144 | 945 | 3,92 MB |
| Premium | 14 | 210 (`qa-pass`) | 14 (`rive-spec-ready`) | 224 | 1.470 | 6,32 MB |
| **Tổng GĐ3** | **23** | **345 `qa-pass`** | **23 `rive-spec-ready`** | **368** | **2.415** | **10,24 MB** |

### Danh sách 9 bộ Free (`avatars/skins/free/<set>/`)
`gom-lam`, `giay-xep`, `den-long`, `mach-sang`, `the-thao`, `thoi-tiet`, `thi-nghiem`, `ban-ve`, `h-ascii`

### Danh sách 14 bộ Premium (`avatars/skins/premium/<set>/`)
`son-mai`, `khoi-voxel`, `tem-thu`, `vu-tru`, `vo-thuat`, `co`, `tham-tu`, `roi-nuoc`, `xuc-xac`, `via-he`, `h-mask`, `h-keycap`, `a-patch` *(G-ARMY)*, `a-nvg` *(G-ARMY)*

---

## 2. Contact Sheets QA GĐ3
- Tổng quan 9 Skin Free: `avatars/qa/gd3-free-overview.png`
- Tổng quan 14 Skin Premium: `avatars/qa/gd3-premium-overview.png`
- Contact sheet chi tiết từng bộ (23 file): `avatars/qa/<set>-contact.png`
- Số liệu đo tự động: `avatars/qa/qa-gd3-free-metrics.json`, `avatars/qa/qa-gd3-premium-metrics.json`

---

## 3. Kiểm định Checklist 8.2 & Bản quyền

| Hạng mục | Kết quả | Bằng chứng |
|---|---|---|
| Thuần vector, `viewBox="0 0 512 512"`, 0 `<image>` / `<text>` / `<filter>` | **ĐẠT** | 345 / 345 SVG vượt qua kiểm tra `lxml` + `resvg` (kể cả `h-ascii` vẽ ký hiệu `#` bằng `<path>`, `thi-nghiem` vẽ pixel art 16-bit bằng `<rect>`) |
| Vùng an toàn 48px & vòng tròn crop 440px | **ĐẠT** | 345 / 345 SVG đạt `max_r ≤ 210 px < 220 px` |
| Tương phản ≥ 3:1 trên cả `#FAF9F5` (Light) và `#0E1116` (Dark) | **ĐẠT** | 345 / 345 SVG đạt (đã sửa tương phản viền mực đậm cho `tem-thu_diec` và nâng sáng `giay-xep_oc` + viền phát sáng cho nhóm nền tối) |
| Đủ 6 trạng thái cho thành viên đại diện + idle cho mọi thành viên | **ĐẠT** | 23/23 bộ × (10 idle + 5 trạng thái phụ) = 345 SVG, xuất đủ 7 cỡ WebP (`16/24/32/48/96/192/512`) |
| Ràng buộc bản quyền (`G-BASE`, `G-ARMY`) | **ĐẠT** | `h-mask` dùng mặt nạ hình học nguyên bản (không Guy Fawkes); `a-patch` & `a-nvg` không sao quân đội, không phù hiệu/cờ thật, không vũ khí, y tế dùng chữ thập xanh lá |
| Ánh xạ tham số lõi → skin (`SkinRegistry.kt`) | **ĐẠT** | `SkinRegistryTest` PASS: xác nhận 46 skin phát hành hợp lệ và 0 bộ `internal-only` rò rỉ vào bản build phát hành |
