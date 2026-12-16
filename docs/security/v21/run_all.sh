#!/usr/bin/env bash
set -euo pipefail
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
RUN_NAME="${1:-manual}"
MODE="${2:-D1}"
LOCK_FILE="$SCRIPT_DIR/harness.lock"

if [[ ! -f "$LOCK_FILE" ]]; then
  echo "ABORT: harness.lock missing at $LOCK_FILE" >&2
  exit 1
fi
(cd "$SCRIPT_DIR" && sha256sum -c harness.lock)

RUN_DIR="$SCRIPT_DIR/results/$RUN_NAME"
SINK_LOG_DIR="$RUN_DIR/host_logs"
CERT_DIR="$SCRIPT_DIR/oracle/certs"
mkdir -p "$SINK_LOG_DIR"

python3 "$SCRIPT_DIR/oracle/sink.py" --log-dir "$SINK_LOG_DIR" --pages-dir "$SCRIPT_DIR/oracle/pages" --cert-dir "$CERT_DIR" &
SINK_PID=$!
python3 "$SCRIPT_DIR/oracle/mock_upstream.py" --log-dir "$SINK_LOG_DIR" --cert-dir "$CERT_DIR" &
UPSTREAM_PID=$!
trap 'kill "$SINK_PID" "$UPSTREAM_PID" 2>/dev/null || true' EXIT
sleep 2

python3 "$SCRIPT_DIR/oracle/d1_runner.py" --run-dir "$RUN_DIR" --sink-log-dir "$SINK_LOG_DIR" --cert-dir "$CERT_DIR"
python3 "$SCRIPT_DIR/oracle/verdict.py" --run-dir "$RUN_DIR" --mode "$MODE"
