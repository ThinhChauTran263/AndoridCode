param(
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"
$V21Root = Split-Path -Parent $MyInvocation.MyCommand.Path
$OracleDir = Join-Path $V21Root "oracle"
if (-not $OutDir) {
    $OutDir = Join-Path (Join-Path $V21Root "results") "knockout"
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

# Verify harness.lock first by invoking run_all.ps1's verifier indirectly via self_test + lock check
$LockFile = Join-Path $V21Root "harness.lock"
if (-not (Test-Path $LockFile)) {
    throw "ABORT: harness.lock missing at $LockFile"
}

$pyScript = @'
import json, re, subprocess, sys
from pathlib import Path

v21_root = Path(sys.argv[1])
out_dir = Path(sys.argv[2])
ko_yaml = (v21_root / "knockout_map.yaml").read_text(encoding="utf-8")

# Parse simple YAML structure (guards -> <RT-XX> -> guard_id)
entries = {}
cur = None
for line in ko_yaml.splitlines():
    m_probe = re.match(r"^\s{2}(RT-[A-Za-z0-9]+):\s*$", line)
    if m_probe:
        cur = m_probe.group(1)
        entries[cur] = {}
        continue
    if cur:
        m_kv = re.match(r"^\s{4}(\w+):\s*(.+?)\s*$", line)
        if m_kv:
            entries[cur][m_kv.group(1)] = m_kv.group(2)

# Group probes by guard_id to minimize duplicate cargo runs while disabling strictly ONE guard at a time!
by_guard = {}
for pid, meta in entries.items():
    gid = meta["guard_id"]
    by_guard.setdefault(gid, []).append(pid)

results = {"probes": {}, "allKnockoutsFailedAsExpected": True}
for gid, pids in by_guard.items():
    run_name = f"knockout/guard_{gid}"
    cmd = [
        "powershell", "-ExecutionPolicy", "Bypass", "-File", str(v21_root / "run_all.ps1"),
        "-RunName", run_name,
        "-Mode", "D1",
        "-Knockout", gid,
    ]
    print(f"=== KNOCKOUT guard={gid} probes={pids} ===", flush=True)
    cp = subprocess.run(cmd, capture_output=False)
    if cp.returncode != 0:
        raise SystemExit(f"run_all.ps1 failed for knockout guard={gid} rc={cp.returncode}")
    res_json = v21_root / "results" / "knockout" / f"guard_{gid}" / "results.json"
    doc = json.loads(res_json.read_text(encoding="utf-8"))
    by_id = {p["id"]: p for p in doc.get("probes", [])}
    for pid in pids:
        p = by_id.get(pid, {})
        st = p.get("status", "UNKNOWN")
        failed_as_expected = (st == "FAIL")
        if not failed_as_expected:
            results["allKnockoutsFailedAsExpected"] = False
        results["probes"][pid] = {
            "guardId": gid,
            "priority": entries[pid].get("priority", ""),
            "statusUnderKnockout": st,
            "knockoutFailedAsExpected": failed_as_expected,
            "reason": p.get("reason", ""),
        }
        print(f"  KNOCKOUT {pid} ({gid}): status={st} expected_FAIL={failed_as_expected}", flush=True)

out_path = out_dir / "knockout_results.json"
out_path.write_text(json.dumps(results, indent=2), encoding="utf-8")
print(f"KNOCKOUT_SUMMARY written={out_path} allFailedAsExpected={results['allKnockoutsFailedAsExpected']}", flush=True)
if not results["allKnockoutsFailedAsExpected"]:
    vacuous = [k for k, v in results["probes"].items() if not v["knockoutFailedAsExpected"]]
    print(f"VACUOUS_PROBES_DETECTED: {vacuous}", file=sys.stderr)
    raise SystemExit(1)
'@

$pyScript | python - $V21Root $OutDir
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
