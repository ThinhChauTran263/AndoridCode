# QA report v2 — khung xương chung

- Bộ: **56** · thành viên: **564** · lỗi: **0**
- G4 trạng thái @24 px: thấp nhất **17.1%** (ngưỡng 15 %), trung bình **27.3%**
- G4 trạng thái @16 px: thấp nhất **15.9%** (ngưỡng 15 %), trung bình **26.2%**
- G9 thành viên cùng bộ @24 px (master icon): thấp nhất **5.0%** (ngưỡng 5%), trung bình **44.6%** trên 2561 cặp

| cổng | kiểm tra | kết quả |
|---|---|---|
| G1 | tên file avatar_<set>_<variant>_<state>_<size>.webp, 7 cỡ × 7 trạng thái/thành viên | PASS |
| G2 | WebP mở được, RGBA, đúng kích thước | PASS |
| G3 | 0 px ngoài vòng crop R220 (512 px) | PASS |
| G4 | mỗi trạng thái khác idle ≥ 15 % @16 px và @24 px (master icon) | PASS |
| G5 | màu đầu ≥ 1.9:1 trên #FAF9F5 và #0E1116 | PASS |
| G6 | thành viên cùng bộ khác nhau ≥ 4 % @48 px | PASS |
| G7 | disabled xám + trong suốt | PASS |
| G8 | bộ nội bộ không lọt vào skins/ hay danh sách phát hành | PASS |
| G9 | thành viên cùng bộ khác nhau ≥ 5% @24 px (master icon) | PASS |
| G10 | icon 32 px không lọt ra ngoài vòng crop | PASS |

8 cặp trạng thái sát ngưỡng nhất @24 px:

- len-soi/cuu-bong/thinking: 17.1%
- bep/chao-wok/thinking: 17.2%
- bep/noi-ham/success: 17.2%
- via-he/noi-che/success: 17.2%
- via-he/noi-bun/thinking: 17.5%
- cong-truong/may-xuc/thinking: 18.0%
- cuu-ho/bo-dam/working: 18.4%
- cong-truong/can-cau/thinking: 18.4%

8 cặp trạng thái sát ngưỡng nhất @16 px:

- bep/chao-wok/thinking: 15.9%
- len-soi/cuu-bong/thinking: 16.2%
- len-soi/oc-len/sleeping: 16.2%
- doi-hinh/du-bi/sleeping: 16.2%
- cong-truong/can-cau/thinking: 16.5%
- cong-truong/may-xuc/thinking: 16.5%
- cong-truong/xe-ui/sleeping: 16.5%
- a-poster/cong-binh/thinking: 16.5%

8 cặp thành viên giống nhau nhất @24 px:

- cong-truong:xe-ben~gian-giao: 5.0%
- h-glitch:xoan-kep~cong: 5.0%
- h-bbs:cassette~dia-cd: 5.1%
- w-objects:cau-pha-le~la-thu-phep: 5.1%
- khoi-voxel:tac-ke-hoa~voi-con: 5.3%
- tau-ngam:tau-ngam~sonar: 5.3%
- tau-ngam:neo~binh-duong-khi: 5.3%
- a-nvg:nguoi-dan-duong~quan-sat-vien: 5.3%
