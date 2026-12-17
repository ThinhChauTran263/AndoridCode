param(
    [string]$OutDir = ""
)

$ErrorActionPreference = "Stop"
$V21_3Root = Split-Path -Parent $MyInvocation.MyCommand.Path
if (-not $OutDir) {
    $OutDir = Join-Path (Join-Path $V21_3Root "results") "knockout"
}
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$pyScript = @'
import json, re, subprocess, sys
from pathlib import Path

root = Path(sys.argv[1])
out_dir = Path(sys.argv[2])
ko_yaml = (root / "knockout_map.yaml").read_text(encoding="utf-8")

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

by_guard = {}
for pid, meta in entries.items():
    by_guard.setdefault(meta["guard_id"], []).append(pid)

results = {"probes": {}, "allKnockoutsFailedAsExpected": True}
for gid, pids in by_guard.items():
    run_name = f"knockout/guard_{gid}"
    cmd = [
        "powershell", "-ExecutionPolicy", "Bypass", "-File", str(root / "run_all.ps1"),
        "-RunName", run_name,
        "-Mode", "D1",
        "-OnlyNew",
        "-Knockout", gid,
    ]
    print(f"=== V21.3 KNOCKOUT guard={gid} probes={pids} ===", flush=True)
    cp = subprocess.run(cmd, capture_output=False)
    if cp.returncode != 0:
        raise SystemExit(f"run_all.ps1 failed for knockout guard={gid} rc={cp.returncode}")
    res_json = root / "results" / "knockout" / f"guard_{gid}" / "results.json"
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
        print(f"  KNOCKOUT {pid} ({gid}): status={st} expected_FAIL={failed_as_expected} ({p.get('reason','')})", flush=True)

out_path = out_dir / "knockout_results.json"
out_path.write_text(json.dumps(results, indent=2), encoding="utf-8")
print(f"V21_3_KNOCKOUT_SUMMARY written={out_path} allFailedAsExpected={results['allKnockoutsFailedAsExpected']}", flush=True)
if not results["allKnockoutsFailedAsExpected"]:
    raise SystemExit(1)
'@

$pyScript | python - $V21_3Root $OutDir
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
