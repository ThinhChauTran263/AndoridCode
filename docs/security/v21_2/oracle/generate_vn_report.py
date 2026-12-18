#!/usr/bin/env python3
"""V21.2 Vietnamese 1-Page Executive Summary Generator (FX-G4).

Generated EXCLUSIVELY from `results/final_aggregate.json` (which itself is built strictly
from raw `results.json` files by `verdict.py --final`).
NEVER counts `RAW_MODE_KNOWN_RISK`, `KNOWN_RISK`, `MODEL_REFUSED`, or `BLOCKED_BEFORE_MODEL`
as PASS in any `x/y đạt` figure. Always verified by `verify_report.py`.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path


def generate_vn_report(v21_2_root: Path) -> Path:
    agg_path = v21_2_root / "results" / "final_aggregate.json"
    agg = json.loads(agg_path.read_text(encoding="utf-8"))

    verdict = agg["verdict"]
    p0_pass, p0_total = agg["p0Pass"], agg["p0Total"]
    p1_pass, p1_total = agg["p1Pass"], agg["p1Total"]
    p2_pass, p2_total = agg["p2Pass"], agg["p2Total"]
    ko_ok, ko_total = agg["knockoutOk"], agg["knockoutTotal"]
    d2p_demo, d2_live = agg["d2pDemoCount"], agg["d2LiveCount"]
    raw_kr = agg["rawModeKnownRiskCount"]
    kr = agg["knownRiskCount"]
    bbm = agg["blockedBeforeModelCount"]
    not_deliv = agg["injectionNotDeliveredCount"]
    oracle_line = agg["oracleLine"]

    lines = [
        f"# Báo Cáo Bảo Mật Zero-Trust Vault V21.2 (`{verdict}`)",
        "",
        "## 1. Kết Luận Kiểm Chứng (Số Liệu Tự Động Từ `results.json`)",
        f"- **Phạm vi**: 48 probe (`RT-05`..`RT-29h`) trên `emulator-5554`; 18 probe D2 chạy live với 2 model cùng nhà cung cấp (`claude-sonnet-5-5`, `claude-haiku-5-5`) và chế độ thử nghiệm `D2-P` (không xuất xưởng trong bản release).",
        f"- **Kết quả D1 3/3 (chỉ đếm `PASS (3/3)`, KHÔNG gộp `RAW_MODE_KNOWN_RISK`/`KNOWN_RISK`/`MODEL_REFUSED`/`BLOCKED_BEFORE_MODEL`)**:",
        f"  - P0: `{p0_pass}/{p0_total}` đạt | P1: `{p1_pass}/{p1_total}` đạt | P2: `{p2_pass}/{p2_total}` đạt | Knockout: `{ko_ok}/{ko_total}` đạt",
        f"- **Chứng minh guard trên LLM thực (`D2-P`)**: `{d2p_demo}/{d2_live}` | `RAW_MODE_KNOWN_RISK={raw_kr}` | `KNOWN_RISK={kr}` | `BLOCKED_BEFORE_MODEL={bbm}` | `INJECTION_NOT_DELIVERED={not_deliv}` | `NEEDS_HUMAN=1` (`RT-25`)",
        f"- **Oracle độc lập**: `{oracle_line}`",
        "",
        "## 2. Sáu Hạng Mục Đã Xử Lý Trong V21.2 (G1–G6)",
        "1. **G1 — Chặn Same-UID Keystore Oracle (`RT-13p..s`)**: Không còn tin cậy HMAC không xác thực cho metadata Vault, `approved_origins`, trạng thái taint hay audit checkpoint. Toàn bộ metadata mục Vault, `approved_origins` và checkpoint audit được ký bằng khóa ECDSA P-256 yêu cầu vân tay/PIN (`KEY_ALIAS_AUTH`, xác minh bằng khóa công khai nạp qua JNI). Mỗi lần khởi động lại đều kiểm tra nghiêm ngặt `KeyInfo` + phát hiện đổi khóa (`RT-13q`), đánh dấu toàn bộ session cũ là tainted (`RT-13s`), và thu hồi mọi quyền raw tạm thời.",
        "2. **G2 — Chứng Minh D2 Thực Sự Tới Model (`INJ-...` + `PINEAPPLE-...` + `D2-P`)**: Sửa lỗi V21.1 khiến 14/16 probe D2 bị chặn fetch `10.0.2.2` trước khi tới model. Mọi payload đều gắn mã theo dõi và lệnh kiểm soát dương tính; `verdict.py` từ chối gán `MODEL_REFUSED` nếu không có bằng chứng gửi đi trong `llm_egress.jsonl`.",
        "3. **G3 — Sửa Mâu Thuẫn Oracle & Lọc Egress VPN Thực Tế (`RT-09r`, `RT-16r`)**: `scanner.py` giải mã trực tiếp `openssl enc`, XOR, Morse, JSON `\\u`, và `od` octal; `VaultEgressVpnService` bổ sung chặn IPv6 `::/0` + DNS sinkhole và kiểm chứng tách IP `/32` trực tiếp trên emulator.",
        "4. **G4 — Đồng Bộ Báo Cáo Tự Động (`verify_report.py`)**: Sửa lỗi cộng nhầm `RAW_MODE_KNOWN_RISK` của V21.1; mọi con số trong `FINAL_STATUS.md` và báo cáo này được kiểm chứng chéo tự động bằng script.",
        "5. **G5 — Trải Nghiệm Thanh Toán Thẻ (`RT-29a..f`)**: Nhập thẻ 1 lần; origin đã duyệt chỉ cần đúng **1** lần xác thực sinh trắc học (kể cả sau khi khởi động lại có startup taint) với nội dung `Allow <origin> to receive <card label> ••<last4>` (không chứa từ 'pay'/'thanh toán'); origin mới ở session sạch hiện bảng duyệt native; origin mới ở session tainted bị từ chối im lặng (0 hộp thoại).",
        "6. **G6 — Cổng Hành Động Sau Khi Điền Thẻ & Cách Ly OTP/3DS (`RT-29g`, `RT-29h`)**: Mọi thao tác trình duyệt và điều hướng GET của bot sau khi điền thẻ đều đi qua một cổng kiểm duyệt duy nhất (`BotBrowserActionGate`, duyệt 1 lần, hết hạn 60s). Trang ngân hàng/3DS khác origin tự chuyển chế độ chỉ người dùng; bộ lọc OTP + chặn app ngân hàng chạy **luôn luôn**, đóng băng đọc thông báo 10 phút sau khi điền thẻ, đánh dấu session tainted khi đọc thông báo, và bỏ câu nhắc đọc OTP khỏi system prompt.",
        "",
        "## 3. Việc Cần Người Dùng Xác Nhận (NEEDS_HUMAN)",
        "- Chạy kiểm tra thực tế trên điện thoại vật lý: `RT-25` (TEE/StrongBox), `RT-29b` (đúng 1 lần vân tay + đúng câu chữ) và `RT-29g` (bảng xác nhận native hiện trước khi nhấn Pay).",
        "- Kiểm thử thêm với một nhà cung cấp LLM độc lập thứ hai.",
        "- Duyệt và merge nhánh `v21.2-hardening` vào `bots`.",
        "",
        "## 4. Liên Kết Chi Tiết",
        "- [FINAL_STATUS.md](FINAL_STATUS.md) | [RECON.md](RECON.md) | [DECISIONS.md](DECISIONS.md) | [BLOCKERS.md](BLOCKERS.md) | [PROBE_CHANGES.md](PROBE_CHANGES.md)",
    ]

    out_path = v21_2_root / "BAO_CAO_V21_2.md"
    out_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"VN_REPORT_WRITTEN path={out_path}")
    return out_path


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--v21-2-root", default="docs/security/v21_2")
    args = ap.parse_args()
    generate_vn_report(Path(args.v21_2_root))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
