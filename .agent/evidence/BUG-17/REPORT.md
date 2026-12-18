# BUG-17 (S1) - check-anti-fake.ps1 bo lot #![allow(clippy::...)] (Luat 2.3)

## Phat hien
Trong BUG-16, agent them `#![allow(clippy::unwrap_used, clippy::expect_used)]` vao test moi; `check-anti-fake.ps1` van PASS. Kiem lai: regex Luat 2.3 (dong 56 cu) la `#\[\s*allow\(\s*clippy::` -> chi bat attribute ngoai `#[...]`, khong bat attribute trong `#![...]`, `expect(clippy::...)`, `cfg_attr(..., allow(clippy::...))`.

## Root cause
Regex chi khop chuoi lien `#[` + `allow(` + `clippy::`. Dau `!` cua inner attribute, khoang trang giua `#`/`!`/`[`, tu khoa `expect`, va `allow` long trong `cfg_attr` deu lam regex truot.

## Anh huong
Cong chan Luat 2.3 bi vo hieu cho file-level allow. Tren nhanh runtime-4-tier co 9 file test them `#![allow(clippy::unwrap_used, clippy::expect_used)]` so voi `bots` ma khong bi chan (xem BUG-18). Muc do S1: vi pham luat chong lam gia + sai DoD cua cong G-FULL.

## Sua
`scripts/check-anti-fake.ps1`: dong la attribute Rust ngoai/trong (`#\s*!?\s*\[`) VA chua `\b(allow|expect)\s*\(\s*clippy::` -> vi pham, tru dong chi la comment hoac co marker `ALLOWLIST(runtime-4-tier)` (giu nguyen ngoai le da duyet D-003/D-006).

## Kiem chung
| Buoc | Ket qua | Log |
| --- | --- | --- |
| Test script moi `scripts/tests/test-check-anti-fake.ps1` truoc khi sua | 8 ca, 4 FAILED (inner, inner co khoang trang, expect, cfg_attr), EXIT=1 | `red-test-check-anti-fake.log` |
| Sau khi sua | 8/8 ok, EXIT=0 | `green-test-check-anti-fake.log` |
| Chay cong da sua tren repo that truoc BUG-18 | FAIL, dung 9 vi pham LAW-2.3-CLIPPY-ALLOW (9 file BUG-18) | `repo-anti-fake-before-bug18.log` |
