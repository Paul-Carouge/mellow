# Frames and input-to-frame times with a perf-probe build (profile signed in, perf-big open last).
# scenario-interactions.ps1 -Exe bin\mellow-probe.exe [-ProfileName perf-desk] [-OutFolder dir] [-Repeat 5]
# Writes probe.jsonl, inputs.jsonl and summary-*.json into OutFolder. Sequence: 30 s idle, channel
# switches, user settings, emoji picker, message menu, server menu, server dialog, hover sweep,
# wheel scroll (400 notches up and down at 60 per second, then 2 000 up to the channel's start),
# window closed to the notification area, shown again, minimized, restored.
param(
  [Parameter(Mandatory)][string]$Exe, [string]$ProfileName = 'perf-desk', [int]$Repeat = 5,
  [string]$OutFolder = (Join-Path $env:LOCALAPPDATA ('mellow-perf\runs\interactions-' + (Get-Date -Format 'yyyyMMdd-HHmmss')))
)
. (Join-Path $PSScriptRoot 'common.ps1')
New-Item -ItemType Directory -Force -Path $OutFolder | Out-Null
$probe = Join-Path $OutFolder 'probe.jsonl'
$log = Join-Path $OutFolder 'inputs.jsonl'
$s = $script:PerfSpots
$process = Start-PerfApp $Exe $ProfileName $probe
$id = $process.Id
function Step([string]$Action, [hashtable]$Arguments = @{}, [string]$Name) {
  $all = @{ Log = $log } + $Arguments
  if ($Name) { $all.Name = $Name }
  Invoke-PerfInput $id $Action $all
}
try {
  if (-not (Wait-PerfProbeMark $probe 'first_history_rows')) { throw 'the history never showed: is the profile signed in?' }
  Step place @{ X = 1800; Y = 1200 }
  Step click @{ X = $s.BigChannel[0]; Y = $s.BigChannel[1] } 'open-big'
  Start-Sleep 5

  Step mark @{} 'idle-start'; Start-Sleep 30; Step mark @{} 'idle-end'

  for ($i = 1; $i -le $Repeat; $i++) {
    Step click @{ X = $s.SalonX; Y = $s.FirstSalonY + ($i - 1) * $s.SalonStep } "switch-salon"; Start-Sleep -Milliseconds 1500
    Step click @{ X = $s.BigChannel[0]; Y = $s.BigChannel[1] } 'switch-big'; Start-Sleep -Milliseconds 1500
  }
  foreach ($surface in @(
      @{ Name = 'settings'; Spot = $s.UserSettings },
      @{ Name = 'emoji-picker'; Spot = $s.EmojiButton },
      @{ Name = 'server-menu'; Spot = $s.ServerMenu })) {
    for ($i = 1; $i -le $Repeat; $i++) {
      Step click @{ X = $surface.Spot[0]; Y = $surface.Spot[1] } $surface.Name; Start-Sleep -Milliseconds 1500
      Step key @{ Key = 27 } "$($surface.Name)-close"; Start-Sleep -Milliseconds 1000
    }
  }
  for ($i = 1; $i -le $Repeat; $i++) {
    Step rclick @{ X = $s.MessageBody[0]; Y = $s.MessageBody[1] } 'message-menu'; Start-Sleep -Milliseconds 1200
    Step key @{ Key = 27 } 'message-menu-close'; Start-Sleep -Milliseconds 800
  }
  # A dialog drawn without the network: the server menu's "Create channel".
  for ($i = 1; $i -le $Repeat; $i++) {
    Step click @{ X = $s.ServerMenu[0]; Y = $s.ServerMenu[1] } 'server-menu-for-dialog'; Start-Sleep -Milliseconds 800
    Step click @{ X = $s.DialogItem[0]; Y = $s.DialogItem[1] } 'dialog'; Start-Sleep -Milliseconds 1500
    Step key @{ Key = 27 } 'dialog-close'; Start-Sleep -Milliseconds 1000
  }
  # Typing in the composer (never sent): characters, then key presses, then the text erased.
  Step click @{ X = $s.Composer[0]; Y = $s.Composer[1] } 'composer-focus'; Start-Sleep 1
  Step mark @{} 'typing-start'
  Step type @{ Text = 'The quick brown fox jumps over the lazy dog, again and again.' } 'typing-chars'
  for ($i = 0; $i -lt 20; $i++) { Step key @{ Key = 0x41 } 'typing-key'; Start-Sleep -Milliseconds 40 }
  for ($i = 0; $i -lt 90; $i++) { Step key @{ Key = 8 } 'typing-backspace'; Start-Sleep -Milliseconds 20 }
  Step mark @{} 'typing-end'
  Step key @{ Key = 27 } 'composer-escape'; Start-Sleep 1

  Step mark @{} 'hover-start'
  for ($i = 0; $i -lt 40; $i++) {
    Step move @{ X = $s.SalonX; Y = $s.FirstSalonY + ($i % 10) * $s.SalonStep } 'hover'; Start-Sleep -Milliseconds 120
  }
  Step move @{ X = $s.Conversation[0]; Y = $s.Conversation[1] } 'hover'; Start-Sleep 2
  Step mark @{} 'hover-end'

  Step wheel @{ X = $s.Conversation[0]; Y = $s.Conversation[1]; Count = 400; Delta = 120; IntervalMs = 16 } 'scroll-up'
  Start-Sleep 1
  Step wheel @{ X = $s.Conversation[0]; Y = $s.Conversation[1]; Count = 400; Delta = -120; IntervalMs = 16 } 'scroll-down'
  Start-Sleep 2
  Step wheel @{ X = $s.Conversation[0]; Y = $s.Conversation[1]; Count = 2000; Delta = 120; IntervalMs = 16 } 'scroll-to-start'
  Start-Sleep 3
  Step click @{ X = $s.BigChannel[0]; Y = $s.BigChannel[1] } 'back-to-latest'; Start-Sleep 3

  Step close @{} 'closed'; Start-Sleep 30; Step mark @{} 'closed-end'
  # A second launch asks the running Mellow to show its window again (single instance).
  Step mark @{} 'show-again'
  $second = Start-PerfApp $Exe $ProfileName $null
  $second.WaitForExit(10000) | Out-Null
  Remove-Item -LiteralPath (Join-Path $script:PerfPidFolder $second.Id) -ErrorAction SilentlyContinue
  Start-Sleep 5
  Step place @{ X = 1800; Y = 1200 }
  Step minimize @{} 'minimized'; Start-Sleep 30; Step mark @{} 'minimized-end'
  Step restore @{} 'restored'; Start-Sleep 5
  Step mark @{} 'end'
  Start-Sleep -Milliseconds 500
} finally {
  Stop-PerfProcess $id
}

$analyze = Join-Path $PSScriptRoot 'analyze.mjs'
& node $analyze $probe --inputs $log | Out-File -Encoding utf8 (Join-Path $OutFolder 'summary-all.json')
foreach ($window in @(@('idle-start', 'idle-end'), @('typing-start', 'typing-end'), @('hover-start', 'hover-end'), @('scroll-up', 'scroll-up-end'), @('scroll-down', 'scroll-down-end'), @('scroll-to-start', 'scroll-to-start-end'), @('closed', 'closed-end'), @('minimized', 'minimized-end'))) {
  & node $analyze $probe --inputs $log --between $window[0] $window[1] | Out-File -Encoding utf8 (Join-Path $OutFolder "summary-$($window[0]).json")
}
"results in $OutFolder"
