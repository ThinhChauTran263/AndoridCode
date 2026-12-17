# Stops only the P2-05 watcher (ui-hosts-watcher.ps1) and its adb logcat child. Nothing else.
$procs = Get-CimInstance Win32_Process | Where-Object {
    ($_.CommandLine -like '*ui-hosts-watcher.ps1*' -and $_.ProcessId -ne $PID) -or
    ($_.Name -eq 'adb.exe' -and $_.CommandLine -like '*logcat*UI_HOSTS*')
}
foreach ($p in $procs) {
    Write-Output ('kill ' + $p.ProcessId + ' ' + $p.Name)
    Stop-Process -Id $p.ProcessId -Force -ErrorAction SilentlyContinue
}
Write-Output ('killed=' + @($procs).Count)
