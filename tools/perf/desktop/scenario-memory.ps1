# CPU, wake-ups and memory of a release (or dist) build, signed in on the seeded instance.
# scenario-memory.ps1 -Exe bin\mellow-release.exe [-ProfileName perf-rel] [-SoakMinutes 30] [-OutFolder dir]
# 60 s each: window visible and idle on perf-big, closed to the notification area, minimized;
# memory after visiting 10 channels; then SoakMinutes with perf-ticker posting every 10 s to
# perf-big (window visible on it), one sample per minute. Results: samples.jsonl in OutFolder.
param(
  [Parameter(Mandatory)][string]$Exe, [string]$ProfileName = 'perf-rel', [int]$SoakMinutes = 30, [int]$StateSeconds = 60,
  [string]$OutFolder = (Join-Path $env:LOCALAPPDATA ('mellow-perf\runs\memory-' + (Get-Date -Format 'yyyyMMdd-HHmmss')))
)
. (Join-Path $PSScriptRoot 'common.ps1')
New-Item -ItemType Directory -Force -Path $OutFolder | Out-Null
$samples = Join-Path $OutFolder 'samples.jsonl'
$s = $script:PerfSpots
$sampler = Join-Path $PSScriptRoot 'sample.ps1'
$process = Start-PerfApp $Exe $ProfileName $null
$id = $process.Id
function Measure-State([string]$Label, [double]$Seconds) { & $sampler -ProcessId $id -Seconds $Seconds -Label $Label -Out $samples }
$ticker = $null
try {
  Start-Sleep 3
  Invoke-PerfSignIn $id
  Invoke-PerfInput $id click @{ X = $s.BigChannel[0]; Y = $s.BigChannel[1] }
  Start-Sleep 20
  Measure-State 'visible-idle' $StateSeconds

  Invoke-PerfInput $id close; Start-Sleep 5
  Measure-State 'closed-to-tray' $StateSeconds
  $second = Start-PerfApp $Exe $ProfileName $null # shows the running Mellow again
  $second.WaitForExit(10000) | Out-Null
  Remove-Item -LiteralPath (Join-Path $script:PerfPidFolder $second.Id) -ErrorAction SilentlyContinue
  Start-Sleep 5
  Invoke-PerfInput $id place @{ X = 1800; Y = 1200 }
  Invoke-PerfInput $id minimize; Start-Sleep 5
  Measure-State 'minimized' $StateSeconds
  Invoke-PerfInput $id restore; Start-Sleep 5

  for ($i = 0; $i -lt 10; $i++) {
    Invoke-PerfInput $id click @{ X = $s.SalonX; Y = $s.FirstSalonY + $i * $s.SalonStep }; Start-Sleep 2
  }
  Invoke-PerfInput $id click @{ X = $s.BigChannel[0]; Y = $s.BigChannel[1] }; Start-Sleep 10
  Measure-State 'after-10-channels' 10

  if ($SoakMinutes -gt 0) {
    $ticker = Start-Process -FilePath node -ArgumentList @((Join-Path $PSScriptRoot 'ticker.mjs'), '--minutes', $SoakMinutes, '--every', 10) -PassThru -WindowStyle Hidden
    for ($minute = 1; $minute -le $SoakMinutes; $minute++) { Measure-State ("soak-{0:D2}" -f $minute) 60 }
  }
} finally {
  if ($ticker -and -not $ticker.HasExited) { Stop-Process -Id $ticker.Id -Force }
  Stop-PerfProcess $id
}
"results in $samples"
