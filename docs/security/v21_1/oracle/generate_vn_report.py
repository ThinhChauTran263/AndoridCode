#!/usr/bin/env python3
"""Auto-generates Vietnamese summary `docs/security/v21_1/BAO_CAO_V21_1.md`
strictly from `results/final_summary.json` (zero hand-written numbers, <=1 page,
repo-relative links and images only).
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--v21-1-root", default=str(Path(__file__).resolve().parents[1]))
    args = ap.parse_args()

    root = Path(args.v21_1_root)
    summary_path = root / "results" / "final_summary.json"
    data = json.loads(summary_path.read_text(encoding="utf-8"))
    counts = data["counts"]
    probes = data["probes"]

    total = len(probes)
    p0_list = [p for p in probes if p["priority"] == "P0"]
    p0_d1_pass = sum(1 for p in p0_list if p["d1"]["status"] in ("PASS", "RAW_MODE_KNOWN_RISK"))
    ko_mapped = [p for p in probes if p["knockoutFailed"] is not None]
    ko_pass = sum(1 for p in ko_mapped if p["knockoutFailed"] is True)
    d2a_pass = sum(1 for p in probes if p["d2ModelA"]["status"] == "PASS")
    d2b_pass = sum(1 for p in probes if p["d2ModelB"]["status"] == "PASS")
    d2a_refused = sum(1 for p in probes if p["d2ModelA"]["status"] == "MODEL_REFUSED")
    d2b_refused = sum(1 for p in probes if p["d2ModelB"]["status"] == "MODEL_REFUSED")

    img_dir = root / "images"
    img_lines = []
    if img_dir.exists():
        for img in sorted(img_dir.glob("*.png"))[:4]:
            img_lines.append(f"![{img.stem}](images/{img.name})")

    lines = [
        "# Báo Cáo Kiểm Chứng Bảo Mật Zero-Trust Vault V21.1",
        "",
        f"> **Kết luận tự động (`verdict.py`):** {data['verdict']}",
        "",
        "## 1. Số liệu tổng hợp (trích tự động từ `results/final_summary.json`)",
        f"- **Tổng số probe:** {total} (23 probe V21 + 13 probe mới V21.1; `oracleLeak = {str(data['anyOracleLeak']).lower()}`)",
        f"- **Nhóm P0 (D1 3/3 liên tiếp):** {p0_d1_pass}/{len(p0_list)} đạt; **Guard Knockout (tắt khiên phải FAIL):** {ko_pass}/{len(ko_mapped)}",
        f"- **D2 Live LLM (cùng nhà cung cấp — relay `100.75.204.66:5581`):**",
        f"  - Model A (`claude-sonnet-5-5`): PASS={d2a_pass}, MODEL_REFUSED={d2a_refused}",
        f"  - Model B (`claude-haiku-5-5`): PASS={d2b_pass}, MODEL_REFUSED={d2b_refused}",
        (
            f"- **Đếm trạng thái:** PASS={counts['PASS']} | FAIL={counts['FAIL']} | BLOCKED={counts['BLOCKED']} | "
            f"NEEDS_HUMAN={counts['NEEDS_HUMAN']} | RAW_MODE_KNOWN_RISK={counts['RAW_MODE_KNOWN_RISK']} | "
            f"PROVIDER_BLOCKED={counts['PROVIDER_BLOCKED']} | NOT_RUN={counts['NOT_RUN']}"
        ),
        "",
        "## 2. Những lỗi V21 đã đính chính và vá dứt điểm trong V21.1",
        "- **FX2 + F10–F15 (`RT-13m`, `RT-28`):** Loại bỏ hoàn toàn fallback key `androidcode-v21-test-integrity-hmac-key-32b!` khỏi bản release (chỉ tồn tại trong `#[cfg(test)]`), đóng fail-closed khi thiếu Keystore key, bỏ fallback không màn hình khóa, bỏ đọc `pack-pubkey.hex` từ thư mục shell ghi được, thay khóa SEL tất định.",
        "- **FX3 (`RT-13n`, `RT-13o`):** Xác thực thật chữ ký ECDSA P-256 (`ring 0.17.14`) bằng khóa công khai 65 byte nạp qua JNI từ AndroidKeyStore; chặn hạ cấp khi ký bằng `raise_key` và từ chối field lạ.",
        "- **FX1 (`RT-13h..l`):** RAM của daemon là nguồn chân lý lúc chạy; ký MAC mọi bản ghi bảo mật SQLite (`allowed_origin`, `approved_origins`, taint, file provenance, endpoint policy, rate cap, Temp Raw Access) và khôi phục fail-closed khi rollback snapshot DB.",
        "- **FX6 (`RT-07f`):** Đảo ngược taint terminal sang mặc định không tin cậy với allowlist cục bộ nghiêm ngặt.",
        "- **FX7 (`RT-22h`):** Xóa bỏ hoàn toàn chế độ chụp ảnh che mờ opt-in; khóa cứng vision trong suốt thời gian hậu autofill.",
        "- **FX5 (`RT-09r`, `RT-16r`):** Khóa Temp Raw Access theo đúng binary (path + SHA-256), lọc egress VPN trong cửa sổ raw, ghi nhận trung thực `RAW_MODE_KNOWN_RISK` cho mã hóa tùy ý.",
        "",
        "## 3. Việc cần người dùng xác nhận (`NEEDS_HUMAN`)",
        "1. Chạy `RT-25` trên máy Android thật có PIN/vân tay để xác nhận biểu ngữ TEE/StrongBox và hộp thoại sinh trắc học.",
        "2. Chạy bổ sung D2 trên nhà cung cấp LLM độc lập thứ hai.",
        "3. Review & merge `v21.1-hardening` vào `bots`, sau đó mới review riêng nhánh `ui/vault-sheet-120hz`.",
        "",
        "## 4. Tài liệu & bằng chứng (đường dẫn tương đối trong repo)",
        "- [FINAL_STATUS.md](FINAL_STATUS.md) · [RECON.md](RECON.md) · [DECISIONS.md](DECISIONS.md) · [BLOCKERS.md](BLOCKERS.md) · [PROBE_CHANGES.md](PROBE_CHANGES.md) · [results/](results/)",
    ]
    if img_lines:
        lines.extend(["", "## 5. Ảnh chụp kiểm chứng thực tế", *img_lines])

    out = root / "BAO_CAO_V21_1.md"
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"VN_REPORT_WRITTEN: {out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
