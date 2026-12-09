# Frames, CPU and wake-ups at rest in every state Melli and the window can be in (perf-probe build,
# profile signed in). scenario-idle.ps1 -Exe bin\mellow-probe.exe [-ProfileName perf-desk] [-Seconds 30]
# States, each sampled for -Seconds: in front (WM_ACTIVATE posted: GPUI takes the window for the
# foreground one, focus does not move), in the background, in front with the user settings open,
# minimized, closed to the notification area, then shown again and in front. Writes probe.jsonl,
# inputs.jsonl, samples.jsonl and summary-<state>.json into OutFolder.
param(
  [Parameter(Mandatory)][string]$Exe, [string]$ProfileName = 'perf-desk', [int]$Seconds = 30,
  [string]$OutFolder = (Join-Path $env:LOCALAPPDATA ('mellow-perf\runs\idle-' + (Get-Date -Format 'yyyyMMdd-HHmmss')))
)
. (Join-Path $PSScriptRoot 'common.ps1')
New-Item -ItemType Directory -Force -Path $OutFolder | Out-Null
$probe = Join-Path $OutFolder 'probe.jsonl'
$log = Join-Path $OutFolder 'inputs.jsonl'
$samples = Join-Path $OutFolder 'samples.jsonl'
$sampler = Join-Path $PSScriptRoot 'sample.ps1'
$s = $script:PerfSpots
$process = Start-PerfApp $Exe $ProfileName $probe
$id = $process.Id
function Step([string]$Action, [hashtable]$Arguments = @{}, [string]$Name) {
  $all = @{ Log = $log } + $Arguments
  if ($Name) { $all.Name = $Name }
  Invoke-PerfInput $id $Action $all
}
# One state: settles 3 s, then samples CPU and wake-ups while the probe counts frames.
function Measure-State([string]$State) {
  Start-Sleep 3
  Step mark @{} $State
  & $sampler -ProcessId $id -Seconds $Seconds -Label $State -Out $samples | Out-Null
  Step mark @{} "$State-end"
}
$states = @()
try {
  if (-not (Wait-PerfProbeMark $probe 'first_history_rows')) { throw 'the history never showed: is the profile signed in?' }
  Step place @{ X = 1800; Y = 1200 }
  Step click @{ X = $s.BigChannel[0]; Y = $s.BigChannel[1] } 'open-big'
  Start-Sleep 5

  Step activate; Measure-State 'front'; $states += 'front'
  Step deactivate; Measure-State 'background'; $states += 'background'
  Step activate
  Step click @{ X = $s.UserSettings[0]; Y = $s.UserSettings[1] } 'settings'; Measure-State 'front-settings'; $states += 'front-settings'
  Step key @{ Key = 27 } 'settings-close'; Start-Sleep 1
  Step minimize; Measure-State 'minimized'; $states += 'minimized'
  Step restore; Start-Sleep 2
  Step close; Measure-State 'closed'; $states += 'closed'
  # A second launch asks the running Mellow to show its window again (single instance).
  $second = Start-PerfApp $Exe $ProfileName $null
  $second.WaitForExit(10000) | Out-Null
  Remove-Item -LiteralPath (Join-Path $script:PerfPidFolder $second.Id) -ErrorAction SilentlyContinue
  Start-Sleep 3
  Step place @{ X = 1800; Y = 1200 }
  Step activate; Measure-State 'shown-again-front'; $states += 'shown-again-front'
} finally {
  Stop-PerfProcess $id
}

$analyze = Join-Path $PSScriptRoot 'analyze.mjs'
foreach ($state in $states) {
  & node $analyze $probe --inputs $log --between $state "$state-end" | Out-File -Encoding utf8 (Join-Path $OutFolder "summary-$state.json")
}
& node (Join-Path $PSScriptRoot 'samples-table.mjs') $samples
"results in $OutFolder"
