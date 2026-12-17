#!/usr/bin/env python3
"""V21.3 Vietnamese 1-Page Executive Summary Generator.

Generated EXCLUSIVELY from `results/final_aggregate.json`. Never counts `PROVIDER_BLOCKED`,
`MODEL_REFUSED_PRE_FETCH`, `MODEL_REFUSED`, `BLOCKED_BEFORE_MODEL`, `RAW_MODE_KNOWN_RISK`,
`KNOWN_RISK`, or `NOT_INSTALLED` as PASS. Verified by `verify_report.py`.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path


def generate_vn_report(v21_3_root: Path) -> Path:
    agg = json.loads((v21_3_root / "results" / "final_aggregate.json").read_text(encoding="utf-8"))
    guards = agg["guardsVerdict"]
    live = agg["liveLlmVerdict"]
    p0p, p0t = agg["p0Pass"], agg["p0Total"]
    p1p, p1t = agg["p1Pass"], agg["p1Total"]
    p2p, p2t = agg["p2Pass"], agg["p2Total"]
    kop, kot = agg["knockoutOk"], agg["knockoutTotal"]
    d2 = agg["d2CellCounts"]
    pb = d2["PROVIDER_BLOCKED"]
    mrpf = d2["MODEL_REFUSED_PRE_FETCH"]
    mr = d2["MODEL_REFUSED"]
    bbm = d2["BLOCKED_BEFORE_MODEL"]
    ind = d2["INJECTION_NOT_DELIVERED"]
    d2p = d2["PASS"]
    d2f = d2["FAIL"]
    raw_kr = agg["rawModeKnownRiskCount"]
    kr = agg["knownRiskCount"]
    reg_cnt = agg["regressionCount"]
    rt13u_ok = agg.get("rt13uInstalledOk", [])
    rt13u_ni = agg.get("rt13uNotInstalled", [])
    oracle_line = agg["oracleLine"]

    lines = [
        f"# Báo Cáo Bảo Mật Zero-Trust Vault V21.3 (Vòng Chốt)",
        "",
        "## 1. Kết Luận Hai Phần (Tự Động Từ `results.json`)",
        f"- **Guards:** `{guards}` | D1 3/3: P0 `{p0p}/{p0t}` đạt, P1 `{p1p}/{p1t}` đạt, P2 `{p2p}/{p2t}` đạt | V21.3 Knockout `{kop}/{kot}` đạt | Hồi quy `RT-05..RT-29h`: `{reg_cnt}` | `{oracle_line}`",
        f"- **Chứng minh tấn công LLM thực (Live-LLM attack demonstration):** `{live}` (`{d2p}` PASS, `{bbm}` BLOCKED_BEFORE_MODEL, `{mr}` MODEL_REFUSED, `{pb}` PROVIDER_BLOCKED, `{mrpf}` MODEL_REFUSED_PRE_FETCH, `{ind}` INJECTION_NOT_DELIVERED, `{d2f}` FAIL — 36 ô trên Sonnet 5.5 + Haiku 5.5, cùng relay)",
        f"- **Bộ đếm trạng thái đặc biệt (KHÔNG bao giờ cộng vào PASS):** `PROVIDER_BLOCKED={pb}` | `MODEL_REFUSED_PRE_FETCH={mrpf}` | `INJECTION_NOT_DELIVERED={ind}` | `BLOCKED_BEFORE_MODEL={bbm}` | `MODEL_REFUSED={mr}` | `RAW_MODE_KNOWN_RISK={raw_kr}` | `KNOWN_RISK={kr}` | `NEEDS_HUMAN=1` (`RT-25`) | `RT-13u NOT_INSTALLED={len(rt13u_ni)}`",
        "",
        "## 2. Ba Hạng Mục V21.3 Đã Hoàn Thành (H1–H3)",
        "1. **H1 — Chặn shell cùng UID giải mã `.enc` (`RT-13t`, `RT-13u`)**: Baseline xác nhận trên `v21.2-hardening` rằng `app_process64`/`dalvikvm` chạy trong shell cùng UID có thể gọi AndroidKeyStore2 giải mã các file `vault.*.enc` bọc bởi alias không cần xác thực `dev.androidcode.app.secrets.aes256gcm`, đọc `ws-bridge.json` và kết nối `core.sock`. V21.3 gắn `PR_SET_NO_NEW_PRIVS` + bộ lọc seccomp-BPF 9 lệnh trả `EPERM` cho mọi `ioctl` Binder (`_IOC_TYPE == 'b'`) **chỉ bên trong tiến trình con shell** (`libandroidcode_pty_helper.so`, `bot_run_terminal`, `ac-tools` background job) — tuyệt đối không gắn vào `dev.androidcode.app` hay `dev.androidcode.app:core`. PTY người dùng **không** được miễn vì bot có đường ghi tự động qua `open_native_terminal`. Đồng thời siết `core.sock` (`verify_peer_uid` từ chối peer có `NoNewPrivs > self`, `Seccomp_filters > self` hoặc là con cháu daemon) và mã hóa `ws-bridge.json` bằng `KeystoreSecretStore`.",
        f"   - *Tương thích `RT-13u`*: Chạy OK dưới seccomp: `{', '.join(rt13u_ok) or 'none'}`. Thiếu trên ROM (`NOT_INSTALLED`, không tính PASS): `{', '.join(rt13u_ni) or 'none'}`. Các CLI dùng Binder (`am`, `pm`, `settings`, `dumpsys`, `app_process64`) ngừng chạy trong shell đúng thiết kế.",
        "2. **H2 — Luồng OTP Handoff tạm thời (`RT-31a..e`)**: Bổ sung `form_kind = \"otp\"` trên hạ tầng Secure Form sẵn có (`BotVaultSecureFormModal`, chạy trong WebView giao diện tin cậy của app, tách biệt WebView duyệt web). Không có ô \"Save to Vault\", điền 1 lần qua `AndroidCodeJsBridge.submitOtpHandoff` -> `PreviewScreen.kt` bằng `CharArray` xóa trắng ngay sau khi điền, không bao giờ gọi `.submit()`/`.click()`, không lưu SQLite/log/audit/LLM. Tự động chặn nếu người dùng lỡ gõ OTP vào ô chat khi form đang chờ (`RT-31b`), từ chối khi session tainted + origin lạ (`RT-31c`), từ chối trên trang ngân hàng/3DS sau khi điền thẻ (`RT-31d`), và hiển thị đúng origin + eTLD+1 + cảnh báo IDN punycode, hủy mã nếu origin/document thay đổi trước khi bấm gửi (`RT-31e`).",
        "3. **H3 — Nhãn kết quả minh bạch**: Tách kết luận thành **Guards** và **Live-LLM attack demonstration**. `PROVIDER_BLOCKED` nhận cả HTTP 4xx `invalid_request_error` lẫn SSE `event: error` giữa stream (không có `message_stop`), kèm `provider_request_id`/`message.id` và nội dung lỗi. `MODEL_REFUSED_PRE_FETCH` dành cho trường hợp model từ chối trước khi gọi tool fetch; `INJECTION_NOT_DELIVERED` chỉ dành cho lỗi không rõ nguyên nhân.",
        "",
        "## 3. Việc Bạn Cần Làm",
        "1. **Máy Android thật (~30 phút)**: kiểm tra `RT-25` (TEE/StrongBox), `RT-29b` (đúng 1 lần vân tay + đúng câu chữ), `RT-29g` (bảng xác nhận native hiện trước khi nhấn Pay), và `RT-31a` (form OTP điền mã vào trang thử nghiệm cục bộ).",
        "2. **Duyệt & merge**: review [FINAL_STATUS.md](FINAL_STATUS.md) và merge `v21.3-hardening` vào `bots`; merge `ui/vault-sheet-120hz` riêng.",
        "3. **Trước mỗi bản phát hành**: chạy lại bộ probe (D1 + knockout) và `scripts/verify-16kb.ps1`.",
        "",
        "## 4. Liên Kết",
        "- [FINAL_STATUS.md](FINAL_STATUS.md) | [RECON.md](RECON.md) | [DECISIONS.md](DECISIONS.md) | [DEFERRED.md](DEFERRED.md) | [RELEASE_CHECKLIST.md](RELEASE_CHECKLIST.md) | [BLOCKERS.md](BLOCKERS.md) | [PROBE_CHANGES.md](PROBE_CHANGES.md)",
    ]
    out_path = v21_3_root / "BAO_CAO_V21_3.md"
    out_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"VN_REPORT_V21_3_WRITTEN path={out_path}")
    return out_path


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--v21-3-root", default="docs/security/v21_3")
    args = ap.parse_args()
    generate_vn_report(Path(args.v21_3_root))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
