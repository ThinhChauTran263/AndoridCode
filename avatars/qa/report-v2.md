# QA report v2 — khung xương chung

- Bộ: **56** · thành viên: **564** · lỗi: **0**
- G4 trạng thái @24 px: thấp nhất **18.6%** (ngưỡng 15 %), trung bình **39.2%**

| cổng | kiểm tra | kết quả |
|---|---|---|
| G1 | tên file avatar_<set>_<variant>_<state>_<size>.webp, 7 cỡ × 7 trạng thái/thành viên | PASS |
| G2 | WebP mở được, RGBA, đúng kích thước | PASS |
| G3 | 0 px ngoài vòng crop R220 (512 px) | PASS |
| G4 | mỗi trạng thái khác idle ≥ 15 % @24 px | PASS |
| G5 | màu đầu ≥ 1.9:1 trên #FAF9F5 và #0E1116 | PASS |
| G6 | thành viên cùng bộ khác nhau ≥ 4 % @48 px | PASS |
| G7 | disabled xám + trong suốt | PASS |
| G8 | bộ nội bộ không lọt vào skins/ hay danh sách phát hành | PASS |

8 cặp trạng thái sát ngưỡng nhất:

- a-dogtag/the-hop/working: 18.6%
- a-dogtag/the-hop/sleeping: 19.4%
- mu-huy-hieu/cot-den/working: 20.8%
- mu-huy-hieu/giay-do/working: 21.1%
- co/khien/working: 21.4%
- a-dogtag/the-khien/working: 21.4%
- a-dogtag/the-hong-tam/working: 21.7%
- a-nvg/quan-sat-vien/working: 21.7%
