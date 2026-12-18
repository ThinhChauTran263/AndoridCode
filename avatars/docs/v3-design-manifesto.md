# Tuyên Ngôn Thiết Kế AndroidCode Avatars v3 — "Ấn Tín Nghệ Nhân" (Artisan Seal & Aperture)

> **Khẩu hiệu chủ đạo (Headline Concept):**
> **"Ấn Tín Nghệ Nhân — Mỗi bot là một con dấu nghề mang khẩu độ tín hiệu, tạc từ chất liệu Việt và biểu tượng chuyên môn, tuyệt đối không dùng đầu tròn kiểu Grok Bot."**
> *(Artisan Seal & Aperture — Every bot is a craft-forged emblem with an architectural signal aperture, shaped from its material and domain symbolism rather than a generic round mascot.)*

---

## 1. Triết lý sáng tạo & 5 Nguyên tắc cốt lõi (5 Transferable Principles)

Thế hệ v2 đã giải quyết tính thống nhất bằng một khung đầu chung, nhưng vẫn còn mang bóng dáng "đầu tròn + hai mắt oval trên kính đen" (vốn là ngôn ngữ thị giác đặc trưng của Grok Bot / các chatbot đại trà). Để AndroidCode đạt đẳng cấp quốc tế và vượt lên trên mặt bằng chung về cả ý niệm lẫn độ tinh xảo ở kích thước siêu nhỏ (16px–24px), toàn bộ v3 được xây dựng trên **5 nguyên tắc chuyển giao bất biến**:

1. **Định hình cá tính trước khi vẽ dáng (*Define personality before silhouette*):** Trước khi đặt nét vector đầu tiên, mỗi bộ và từng thành viên phải trả lời được câu hỏi: *"Nhân vật này giữ vai trò gì, tính khí ra sao, phản ứng thế nào khi gặp lỗi hay khi tập trung?"*. Hình dáng là hệ quả của tính cách, không phải lớp vỏ trang trí.
2. **Mỗi thành viên mang một đạo cụ vai trò đọc được ngay ở 16px (*Give every member a role prop readable at 16px*):** Không dựa vào đổi màu đầu để phân biệt thành viên cùng bộ. Mỗi thành viên sở hữu một **chi tiết biên ngoài (silhouette crest/notch/prop)** đủ đậm (≥2.5px sau khi raster về 16px) để phân biệt rõ ràng ngay cả khi chuyển hoàn toàn sang **đen trắng (monochrome silhouette)**.
3. **Dựng hình khối từ chất liệu hoặc biểu tượng đặc trưng của bộ thay vì đầu tròn (*Base the silhouette on the set's material or symbol instead of a round head*):** Cấm tuyệt đối khối đầu tròn, khối viên thuốc (pill visor) và công thức hai mắt oval. Mỗi bộ kế thừa trực tiếp đường nét kiến trúc của chất liệu gốc: cổ thắt miệng loe của gốm Bát Tràng, nếp gấp sắc của giấy origami, nan tre bát giác của đèn lồng Hội An, bài vị sơn mài vát cạnh, vi mạch chân vàng PCB, khiên câu lạc bộ bóng đá, mũi khí động học F1...
4. **Chuyển động sinh ra từ nhịp sinh học và trạng thái công việc (*Drive motion from biological rhythms and work states*):** Trạng thái không chỉ là đổi màu đèn hay chớp mắt. Mỗi trạng thái (`idle`, `thinking`, `working`, `success`, `error`, `sleeping`, `disabled`) kết hợp đồng thời **3 lớp biến đổi**: (a) hình thái khẩu độ tín hiệu bên trong, (b) tư thế/trọng tâm hình khối (nghiêng đầu chiêm nghiệm `-10°`, chồm người làm việc `+9°`, vươn cao chiến thắng, chùng xuống khi ngủ), và (c) tín hiệu ngoại vi (huy hiệu góc trên phải/trái).
5. **Giữ nét thủ công tinh tế và bản sắc Việt (*Keep handcrafted imperfection and Vietnamese character*):** Tôn vinh tỉ lệ thủ công Á Đông, chất men gốm lam, sơn mài thếp vàng, len đan tay, tem Đông Dương, lam phục Vovinam kết hợp với kỷ luật hình học tối giản kiểu áp-phích Thụy Sĩ (Swiss poster clarity) để đạt độ sắc nét chuẩn quốc tế.

### Ngôn ngữ khuôn mặt nguyên bản v3: "Khẩu Độ Tín Hiệu" (*Signal Aperture*)
Thay vì hai mắt tròn/oval kiểu hoạt hình, mọi bot v3 giao tiếp qua một **Khẩu Độ Bát Giác Vát Cạnh** (*Chamfered Signal Aperture*) khảm sâu vào thân ấn tín:
- `idle`: **Thanh Chân Trời Tách Đôi + Viên Đá Khóa Hình Thoi** (điềm tĩnh, quan sát, chuẩn mực bảo tàng).
- `thinking`: **Bộ Ba Hình Thoi Tinh Bàn Nghiêng Lên** + thân nghiêng `-10°` + vòng quỹ đạo góc trên phải.
- `working`: **Mũi Tên Kép `>>` Xung Nhịp** + tư thế chồm tới `+9°` + huy hiệu thoi năng lượng màu hổ phách góc trên trái.
- `success`: **Dấu Ấn Kiểm Chứng Nở Rộ** + tư thế vươn cao + ấn tròn ngọc lục bảo góc trên phải.
- `error`: **Nhát Cắt Chéo Cảnh Báo** màu chu sa `#FF4D4F` + giật lùi `-6°` + tam giác cảnh báo góc trên phải.
- `sleeping`: **Cửa Chớp Trăng Khuyết Khép Xuống** + thân hạ thấp `+30u` trong màn sương chàm + dấu `Z` góc trên phải.
- `disabled`: **Ấn Đá Đơn Sắc Khép Kín** (xám trung tính tuyệt đối, max chroma = 0, độ mờ 52%).

---

## 2. Cá tính, Câu chuyện & Biểu tượng của 15 Bộ Cốt Lõi

### A. 8 Bộ Nguyên Bản (Original Artisan Sets)

| # | Bộ (Slug) | Cá tính & Câu chuyện | Hình khối chất liệu (Silhouette) | Biểu tượng & Dấu ấn Việt |
|---|---|---|---|---|
| 1 | **Gốm Lam** (`gom-lam`) | Điềm đạm, bền bỉ, sâu sắc như nghệ nhân giữ lửa lò nung. | Thân bình gốm vuốt tay (cổ thắt, vai phình, đế tiện chân vòng). | Men ngà Bát Tràng `#EFECE2` + chàm coban `#205493` + chỉ vàng lò nung `#C89D46`. |
| 2 | **Giấy Xếp** (`giay-xep`) | Nhanh nhạy, sắc sảo, biến hóa linh hoạt trong lập trình hàm. | Đa giác cánh diều / hạc giấy gấp nếp sắc cạnh, hai mặt sáng-tối. | Giấy dó kem `#EFE5D2` + nếp gấp đỏ son `#D96A32` gợi ký hiệu cú pháp code. |
| 3 | **Đèn Lồng** (`den-long`) | Ấm áp, dẫn đường, giữ nhịp bình tĩnh cho phiên làm việc đêm. | Thân đèn lồng bát giác Hội An có chỏm gỗ tiện trên-dưới và tua rua. | Lụa đỏ cam `#D9492A` tỏa ánh vàng ấm `#F2A531` trên khung gỗ nâu trầm. |
| 4 | **Sơn Mài** (`son-mai`) | Uy nghiêm, quý phái, chính xác tuyệt đối như tác phẩm bảo tàng. | Bài vị bát giác vát cạnh (chamfered imperial plaque) viền vàng. | Sơn then `#221616` + sơn son `#9E2323` + thếp vàng Hạ Thái `#E4B94D`. |
| 5 | **Len Sợi** (`len-soi`) | Gần gũi, kiên nhẫn, chăm chút từng mũi đan và từng commit nhỏ. | Khối cuộn len vương miện sò (scalloped skein) với đường mũi đan nổi. | Đất nung ấm `#C95E42` + sợi kem `#E8C38E` + chỉ xanh rêu `#2F6B62`. |
| 6 | **Khối Voxel** (`khoi-voxel`) | Cấu trúc, mạch lạc, tư duy theo mô-đun và kiến trúc hệ thống. | Thành lũy lục giác đẳng cự (isometric stepped citadel) 3 mặt khối. | Ngọc bích `#2B8A6E` + mặt bóng sâu `#1D5E4D` + đỉnh vàng cát `#E8B949`. |
| 7 | **Tem Thư** (`tem-thu`) | Chu đáo, lưu trữ, kết nối thông tin xuyên thời gian và khoảng cách. | Khung tem bưu chính có răng cưa (perforated dentil rectangle). | Xanh lục cổ điển `#2B6F6C` + giấy lưu trữ `#EFE6CE` + dấu bưu điện đỏ gạch. |
| 8 | **Mạch Sáng** (`mach-sang`) | Sắc bén, tốc độ, mang tinh thần kỹ sư phần cứng và lõi máy. | Chip bán dẫn bát giác vát góc với các chân đồng vàng vươn ra biên. | Bo mạch xanh ngọc đậm `#144B42` + mạch in đồng vàng `#E9B949` + xung cyan. |

### B. 7 Bộ Theo Lĩnh Vực (Domain-Themed Sets)

| # | Bộ (Slug) | Cá tính & Câu chuyện | Hình khối biểu tượng (Silhouette) | Biểu tượng chuyên ngành |
|---|---|---|---|---|
| 9 | **Quân Sự** (`quan-su`) | Kỷ luật, cảnh giới, bảo vệ hệ thống trước mọi rủi ro. | Khiên giáp lục giác chiến thuật vát vai sắc gọn. | Xanh ô-liu `#43593E` + vạch cấp hàm chữ V màu hổ phách `#E0A43B`. |
| 10 | **Thể Thao** (`the-thao`) | Bùng nổ, bền sức, thúc đẩy tiến độ không ngừng nghỉ. | Lưỡi khiên khí động học nghiêng về phía trước kèm vây tốc độ. | Xanh coban sân vận động `#1E60D5` + dải xanh chanh năng lượng `#A8E838`. |
| 11 | **Đội Hình** (`doi-hinh`) | Đồng đội, chiến thuật, mỗi vị trí giữ đúng kỷ luật sân cỏ. | Huy hiệu câu lạc bộ bóng đá (vai ngang, mũi nhọn đáy) biến hóa theo vị trí. | Cỏ sân `#19724B` + áo đấu đỏ `#C92A37` + viền cúp vàng `#ECC042`. |
| 12 | **Đua Xe F1** (`dua-xe`) | Siêu tốc, chuẩn xác từng mili-giây telemetry. | Mũi xe khí động học (F1 wedge-nose) kèm thanh Halo và cánh gió. | Đỏ đường đua `#D82630` + sợi carbon `#222730` + vạch đo vàng `#F7B538`. |
| 13 | **Vũ Trụ** (`vu-tru`) | Khám phá, tĩnh tại trong chân không, nhìn xa toàn cảnh. | Khoang chỉ huy quỹ đạo hình delta (orbital capsule) kèm cánh pin mặt trời. | Titan vũ trụ `#2C3E5E` + lá chắn nhiệt vàng kim `#F2BA49` + tín hiệu sao. |
| 14 | **Võ Thuật Vovinam** (`vo-thuat`) | Chính trực, cương nhu phối triển, tinh thần Việt Võ Đạo. | Ấn triện võ đạo đứng vát cạnh kèm nút thắt đai vàng đặc trưng. | Lam phục Vovinam `#1856A3` + mực tàu `#19202B` + đai vàng `#F2C94C`. |
| 15 | **Cờ Thủy Tinh** (`co`) | Chiến lược, lạnh lùng, tính trước nhiều nước đi. | Lăng kính quân cờ thủy tinh đa diện đặt trên đế đá cẩm thạch. | Thủy tinh lam sương `#3A7EC2` + mảng phản xạ ánh sáng sắc + đế đen tuyền. |

### C. Kế thừa cho 41 bộ còn lại trong thư viện 56 bộ
41 bộ mở rộng (20 bộ lĩnh vực như `cuu-ho`, `bep`, `dan-nhac`, `roi-nuoc`, `mecha`..., 6 bộ Hacker `h-*`, 6 bộ US Army `a-*`, 3 bộ Siêu anh hùng nội bộ `s-*`, 3 bộ Phù thủy nội bộ `w-*`, 3 bộ Red Devils `mu-*`) đều kế thừa nguyên trạng **Kiến trúc 3 lớp v3**:
1. Chọn một trong 15 khung hình khối chất liệu gần nhất (hoặc định nghĩa polygon riêng theo đúng chuẩn `crop R=218`).
2. Gắn bộ đạo cụ biên ngoài (`role_prop_svg`) riêng cho từng thành viên sao cho đạt `mono_16_min >= 7%`.
3. Kế thừa chung toàn bộ bộ máy **Khẩu Độ Tín Hiệu 7 trạng thái** và bộ kiểm định tự động G1–G10.

---

## 3. Đặc tả Thiết kế Lại Chi tiết cho 2 Bộ Yếu Nhất ở v2: `Len Sợi` & `Đội Hình`

Ở v2, hai bộ này chạm sát ngưỡng 15% (`len-soi/cuu-bong/thinking` chỉ đạt **16.2% @16px / 17.1% @24px** và `doi-hinh/du-bi/sleeping` đạt **16.2% @16px**), đồng thời các thành viên cùng bộ ở 16px chủ yếu dựa vào màu đầu để phân biệt. v3 tái thiết kế tận gốc như sau:

### 3.1. Bộ `Len Sợi` (`len-soi`) — Tái thiết kế toàn diện
- **Hình khối mới:** Bỏ hẳn khối đầu tròn; thay bằng **Khối Cuộn Len Vương Miện Sò** (*Scalloped Knit-Crown Octagon*) với đường chỉ đan nét đứt trên/dưới bằng màu sợi kem `#E8C38E`, tạo cảm giác ấm áp thủ công ngay từ biên ngoài.
- **Chiến lược phân biệt 16px không phụ thuộc màu đầu (10 đạo cụ biên ngoài):**
  1. `sau-commit` (*Sâu Commit*): Đôi râu ăng-ten len có hạt tròn ở đỉnh (tạo 2 chỏm tách rộng phía trên).
  2. `muc-nhanh` (*Mực Nhánh*): Chóp đỉnh tam giác + 4 tua len rủ xuống đáy (kéo dài biên dưới).
  3. `nhim-gai` (*Nhím Gai*): Quạt 5 gai len nhọn tỏa đều nửa trên (biên trên răng cưa mạnh).
  4. `ngai-ngu` (*Ngài Ngủ*): Đôi cánh nỉ bản rộng hai bên hông (mở rộng trục ngang mạnh nhất bộ).
  5. `bo-bug` (*Bọ Bug*): Sừng chữ Y thẳng đứng ở đỉnh + đôi kẹp vuông nhỏ hai bên hông.
  6. `nam-sprite` (*Nấm Sprite*): Mũ nấm đan móc trùm rộng toàn bộ phần trên kèm chấm trắng.
  7. `cuu-bong` (*Cừu Bông*): Chỏm bông đỉnh tròn + đôi tai len rủ chéo hai bên má.
  8. `giun-khan` (*Giun Khăn*): Đai khăn quàng ngang đáy + đuôi khăn rủ bất đối xứng về góc dưới phải.
  9. `oc-len` (*Ốc Len*): Vỏ ốc xoắn lớn nhô hẳn sang bên phải + râu đơn góc trên trái (bất đối xứng mạnh).
  10. `doi-dem` (*Dơi Đêm*): Tai dơi nhọn cao hai góc trên + cánh góc cạnh nhọn hai bên hông dưới.
- **Kết quả đo v3 thực tế:**
  - Phân biệt đơn sắc không màu: `mono@16px` min **7.8%**, mean **19.4%**; `mono@24px` min **8.5%**, mean **18.6%**.
  - Khác biệt trạng thái toàn bộ 10 thành viên × 6 trạng thái (60 phép đo): `@16px` min **26.7%**, mean **42.3%**; `@24px` min **33.1%**, mean **50.8%**. Riêng `cuu-bong/thinking` tăng từ **16.2% → 38.7% @16px** và **17.1% → 53.1% @24px**!

### 3.2. Bộ `Đội Hình` (`doi-hinh`) — Tái thiết kế toàn diện
- **Hình khối mới:** **Huy Hiệu Câu Lạc Bộ Bóng Đá** (*Heraldic Club Crest*) vai ngang vững chãi, mũi đáy nhọn, sọc sân cỏ `#19724B` phối đỏ `#C92A37` và viền vàng `#ECC042`.
- **Chiến lược phân biệt 16px không phụ thuộc màu đầu (10 đạo cụ chiến thuật):**
  1. `thu-mon` (*Thủ Môn*): Khung xà ngang cầu môn phía trên + đôi găng tay bản lớn ôm hai bên hông.
  2. `trung-ve` (*Trung Vệ*): 3 tháp pháo thành lũy (battlement merlons) xếp hàng trên đỉnh khiên.
  3. `hau-ve-canh` (*Hậu Vệ Cánh*): Đôi cánh mũi tên vát ngang hai bên sườn (tốc độ biên).
  4. `tien-ve-kien-thiet` (*Kiến Thiết*): La bàn 4 hướng hình thoi đỉnh cao + 2 mũi chỉ ngang hai bên.
  5. `tien-ve-canh` (*Tiền Vệ Cánh*): Cánh tia chớp vút lên góc trên phải + cựa tốc độ góc dưới trái.
  6. `tien-dao` (*Tiền Đạo*): Mũi giáo nhọn cao ở đỉnh + mũi đuôi nhọn kéo dài xuống đáy (trục dọc sắc nhất).
  7. `doi-truong` (*Đội Trưởng*): Vương miện 3 đỉnh vàng rực + băng tay đội trưởng nổi hẳn bên sườn trái.
  8. `du-bi` (*Dự Bị*): Cờ thay người cắm thẳng góc trên phải + thanh ghế dự bị nằm ngang dưới đáy.
  9. `trong-tai` (*Trọng Tài*): Thẻ vàng giơ nghiêng góc trên trái + vòng còi tròn nhô bên phải.
  10. `huan-luyen-vien` (*HLV*): Đỉnh bảng sa bàn chiến thuật + vòm tai nghe chỉ đạo vòng bên trái.
- **Kết quả đo v3 thực tế:**
  - Phân biệt đơn sắc không màu: `mono@16px` min **7.4%**, mean **20.4%**; `mono@24px` min **8.6%**, mean **21.8%**; màu đầy đủ `color@16px` min **12.5%**, `color@24px` min **12.6%**, mean **31.7%**.
  - Khác biệt trạng thái toàn bộ 60 phép đo: `@16px` min **27.8%**, mean **50.0%**; `@24px` min **35.4%**, mean **56.0%**. Riêng `du-bi/sleeping` tăng từ **16.2% → 29.4% @16px** và đạt **35.4% @24px**!

---

## 4. Bộ Mẫu Hoàn Chỉnh (Fully Worked Example Set): `Gốm Lam` (`gom-lam`)

`Gốm Lam` được chọn làm bộ mẫu chuẩn mực nhất cho tinh thần **"Ấn Tín Nghệ Nhân"** vì kết hợp trọn vẹn kỹ thuật gốm men lam Bát Tràng (Việt Nam) với tính biểu trưng từng vật dụng đời sống — mỗi thành viên mang một hình dáng đồ gốm có thật và một vai trò tinh thần riêng trong trợ lý AI:

| # | Thành viên | Vai trò & Ý nghĩa biểu tượng | Biến thể hình khối & Đạo cụ 16px | Xử lý thị giác & Men màu |
|---|---|---|---|---|
| 1 | `am-tra` (*Ấm Trà*) | **Chủ tọa mở đầu phiên làm việc** — châm trà mời khách, khởi tạo ngữ cảnh ấm áp. | Vòi ấm vươn góc trên trái + quai cầm cong bên phải + núm nắp vàng đỉnh. | Thân men ngà `#EFECE2`, vòi & quai chàm coban `#205493`, núm vàng `#C89D46`. |
| 2 | `chum` (*Chum Gốm*) | **Kho lưu trữ & Bộ nhớ dài hạn** — chứa đựng tri thức bền vững qua nhiều phiên. | Hai tai chum vuông vức đối xứng ở vai trên, thân chắc nịch. | Đường viền vai coban đậm `#1E4B85`, nhấn cảm giác đầy đặn vững chãi. |
| 3 | `lo-la` (*Lọ Lá*) | **Sáng tạo & Khơi nguồn ý tưởng** — miệng loe đón gió như lá sen mở. | Miệng loe hình thang ngược lớn trên đỉnh cổ bình, tạo hình chữ Y rõ ở 16px. | Cổ men xanh lam ngọc `#23628F` chuyển xuống thân ngà thanh thoát. |
| 4 | `nghien-muc` (*Nghiên Mực*) | **Biên soạn, ghi chép & viết tài liệu** — khí chất học giả cổ điển. | Bệ đế ngang rộng vững dưới đáy + quản bút lông dựng thẳng sát cạnh phải. | Đế coban trầm `#1A3D6E`, thân bút điểm vàng đồng `#C89D46`. |
| 5 | `bat-nap` (*Bát Nắp*) | **Đóng gói, bảo mật & giữ nhiệt tác vụ** — che chở dữ liệu nhạy cảm. | Nắp vòm rộng nhô ra khỏi vai bình + chóp nụ sen nhọn ở đỉnh. | Nắp men lam sáng `#2B5E9E`, chóp sen ánh vàng nổi bật trên cả nền sáng/tối. |
| 6 | `ho-lo` (*Hồ Lô*) | **Chữa lỗi (Debug) & Hồi phục hệ thống** — biểu tượng bình thuốc giải trừ sự cố. | Bầu hồ lô nhỏ xếp tầng trên cổ + đai thắt eo vàng đồng ngang cổ. | Hình số 8 đứng dễ nhận diện tuyệt đối ở 16px đơn sắc. |
| 7 | `lu-huong` (*Lư Hương*) | **Tập trung sâu (Deep Focus) & Tĩnh tâm** — giữ không gian suy luận không nhiễu. | Đôi tai lư chữ U vươn cao hai góc trên + 2 chân đỉnh vuông dưới đáy. | Dáng đỉnh đồng/gốm trang nghiêm với sắc chàm trầm `#264B7A`. |
| 8 | `ca-cham` (*Ca Chạm*) | **Tác vụ nhanh hằng ngày** — tiện dụng, gần gũi như tách cà phê sáng của lập trình viên. | Quai vuông ngoại cỡ chỉ nằm bên phải (bất đối xứng mạnh về phía phải). | Quai đậm nét `#225B99` dễ đọc ngay ở 16px không cần chi tiết nhỏ. |
| 9 | `chuong` (*Chuông Gốm*) | **Thông báo, nhắc lịch & Cảnh báo** — âm thanh trong trẻo đúng lúc. | Vòng treo tròn trên đỉnh + quả lắc vàng nhô rõ dưới đáy bình. | Trục đối xứng dọc với hai vòng tròn trên-dưới sắc nét ở 16px. |
| 10 | `chen-doi` (*Chén Đôi*) | **Cộng tác & Đối thoại hai chiều** — luôn có chén bạn đồng hành cạnh chén chủ. | Chén con đặt lồng lệch ở góc dưới trái kèm chỉ miệng vàng. | Tạo hình khối kép lệch trái không thể nhầm với bất kỳ thành viên nào khác. |

- **Kiểm chứng định lượng cho `Gốm Lam`:**
  - Phân biệt đơn sắc (45 cặp): `mono@16px` min **7.9%**, mean **20.9%**; `mono@24px` min **7.1%**, mean **21.5%**.
  - Khác biệt 7 trạng thái (60 phép đo): `@16px` min **22.2%**, mean **40.2%**; `@24px` min **35.7%**, mean **51.2%**.

---

*Tài liệu kỹ thuật kèm theo (kiến trúc lớp SVG, 4 giải pháp triệt tiêu điểm yếu v2, quy trình kiểm thử trên máy Android thật và lộ trình tích hợp Rive `.riv` thực chiến): xem `avatars/docs/v3-design-direction.md`.*
