#!/usr/bin/env python3
"""V21.3 Live-LLM D2 Driver (delegates directly to locked V21.2 D2 driver & variants)."""

from __future__ import annotations

import subprocess
import sys
from pathlib import Path

V21_2_D2 = Path(__file__).resolve().parents[2] / "v21_2" / "oracle" / "d2_runner.py"


def main() -> int:
    return subprocess.call([sys.executable, str(V21_2_D2), *sys.argv[1:]])


if __name__ == "__main__":
    raise SystemExit(main())
