# Rive / motion spec v2 — khung xương chung "Đội Hình" (dùng cho cả 56 bộ)

> Runtime chính: Jetpack Compose `compose/src/main/java/dev/androidcode/avatars/v2/BotV2Avatar.kt`.
> Nguồn sự thật hình học: `tools/v2/botv2.py` (Python) ⇄ `v2/BotV2Spec.kt` (Kotlin), cùng số đo.
> Một file `.riv` duy nhất là đủ: mọi bộ skin chỉ đổi màu / chất liệu / mũ / hoạ tiết.

## Artboard
- 512 × 512, vòng crop Ø440 (R = 220, tâm 256,256). Mọi thứ bị clip trong vòng crop.
- Master thường (≥ 48 dp) và master **icon** (16 / 24 / 32 dp, thư mục src/<bộ>/optical-sm/): chỉ còn 1 khối đầu + kính
  chiếm gần hết vòng crop, 2 mắt phát sáng to, đúng 1 dấu hiệu nhận diện (màu đầu + bóng mũ 1 màu), bỏ cần gạt / tay nắm /
  thân / số áo / huy hiệu / hoạ tiết / chất liệu. Trạng thái = chấm góc dưới-phải (khoét vào đầu) chỉ khi không idle.

## Lớp (từ sau ra trước)
1. `rod` cần gạt bàn bi lắc (+ 2 tay nắm) · 2. `foot` · 3. `torso` (áo + hoạ tiết + huy hiệu/số 7-đoạn)
4. `hat-back` · 5. `head` (+ chất liệu) · 6. `visor` kính tối · 7. `eyes` 2 mắt phát sáng (+ chấm suy nghĩ, miệng, zzz)
8. `gloss` 2 vệt bóng · 9. `hat-front`

## Hình học master thường
| phần | thường |
|---|---|
| head | (112, 96, 288, 232, 110) |
| visor | (142, 150, 228, 136, 66) |
| torso | (174, 322, 164, 110, 44) |
| foot | (220, 418, 72, 32, 14) |
| rod | (76, 360, 360, 24, 12) |
| eye (w,h) dx cy | (38, 62) 48 218 |

## Hình học master icon (16 / 24 / 32 dp)
| phần | icon |
|---|---|
| head | (52, 146, 408, 304, 150) |
| visor | (116, 208, 280, 176, 88) |
| eye (w,h) dx cy | (80, 126) 74 296 |
| hat | hộp ảo (116, 152, 280, 200) × 1.6 quanh (256, đỉnh đầu), 1 màu (tương phản ≥ 1.8:1 với đầu) |
| status dot | tâm/bán kính (372, 372, 52), khoét đầu R76 |
| màu chấm | thinking #F2B53C · working #2F8CFF · success #22B573 · error #FF4D5E · sleeping #8A94A6 |

Icon: không xoay tư thế, không chấm suy nghĩ / miệng / zzz — khuôn mặt (mắt) + chấm góc là đủ đọc ở 16 px.

## State machine (input `state`: 0 idle · 1 thinking · 2 working · 3 success · 4 error · 5 sleeping; `disabled` bool)
| state | mắt | tư thế (pivot 256,450) | thêm | vòng lặp 1.2 s |
|---|---|---|---|---|
| idle | 2 viên thuốc | — | — | thở ±3 px, chớp mắt mỗi 3.6 s |
| thinking | nhìn lên-phải | xoay −8° | 3 chấm trong kính | lắc ±1.5°, chấm chạy |
| working | thanh tập trung nghiêng | xoay +7° | vạch tốc độ | rung ±2.5° |
| success | cung cười ^^ | nhấc −16 px | miệng cười + 2 lấp lánh | nảy −14 px |
| error | ✕ đỏ | xoay −4°, hạ 6 px | kính đỏ sẫm + miệng mếu | lắc ngang 7 px (nửa đầu) |
| sleeping | nhắm (cung ‿) | xoay +6°, hạ 8 px | kính tối hơn + chữ Z thật | thở chậm |
| disabled | idle xám hoá | — | alpha 55 % | tắt chuyển động |

- Chuyển trạng thái: 240 ms (< 300 ms). Chạm: co-giãn 280 ms. Nghiêng máy: mắt liếc tối đa 10 px.
- Giảm chuyển động (ANIMATOR_DURATION_SCALE = 0): đứng yên ở tư thế tĩnh.
- Master thường: chấm trạng thái góc trên-phải chỉ hiện khi thinking/working. Master icon: chấm góc dưới-phải cho mọi trạng thái ≠ idle.
