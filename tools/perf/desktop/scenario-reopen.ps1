# Memory across closing the window to the notification area and showing it again (ADR-0056).
# scenario-reopen.ps1 -Exe bin\mellow-release.exe [-ProfileName perf-cyc] [-Cycles 6]
# Prints one sample.ps1 line (5 s) after sign-in and after each cycle: a growing private-bytes
# column is memory the closed windows left behind.
param([Parameter(Mandatory)][string]$Exe, [string]$ProfileName = 'perf-cyc', [int]$Cycles = 6, [string]$Out)
. (Join-Path $PSScriptRoot 'common.ps1')
$s = $script:PerfSpots
$sampler = Join-Path $PSScriptRoot 'sample.ps1'
$process = Start-PerfApp $Exe $ProfileName $null
$id = $process.Id
try {
  Start-Sleep 3
  Invoke-PerfSignIn $id
  Invoke-PerfInput $id click @{ X = $s.BigChannel[0]; Y = $s.BigChannel[1] }; Start-Sleep 10
  & $sampler -ProcessId $id -Seconds 5 -Label 'cycle-0' -Out $Out
  for ($cycle = 1; $cycle -le $Cycles; $cycle++) {
    Invoke-PerfInput $id close; Start-Sleep 3
    $again = Start-PerfApp $Exe $ProfileName $null
    $again.WaitForExit(10000) | Out-Null
    Remove-Item -LiteralPath (Join-Path $script:PerfPidFolder $again.Id) -ErrorAction SilentlyContinue
    Start-Sleep 5
    & $sampler -ProcessId $id -Seconds 5 -Label "cycle-$cycle" -Out $Out
  }
} finally {
  Stop-PerfProcess $id
}
