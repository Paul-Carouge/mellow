# Launch to first useful frame (the open channel's history presented), N runs, perf-probe build.
# startup.ps1 -Exe <mellow.exe built with --features perf-probe> -ProfileName perf-<name> [-Runs 5] [-Cold] [-OutFolder dir]
# The profile must already be signed in (perf-probe builds keep loopback sessions) with a text
# channel open. -Cold first copies the executable with unbuffered I/O (xcopy /J) to a new path, so
# none of its pages are in the file cache and Windows has no prefetch trace for it: the closest
# to a first launch after an install that needs no administrator rights. System DLLs, the GPU
# driver and DirectWrite's font cache stay warm (flushing them needs admin rights).
param(
  [Parameter(Mandatory)][string]$Exe, [Parameter(Mandatory)][string]$ProfileName, [int]$Runs = 5, [switch]$Cold,
  [string]$OutFolder = (Join-Path $env:LOCALAPPDATA 'mellow-perf\startup'), [int]$TimeoutSeconds = 30
)
. (Join-Path $PSScriptRoot 'common.ps1')
New-Item -ItemType Directory -Force -Path $OutFolder | Out-Null
$analyze = Join-Path $PSScriptRoot 'analyze.mjs'
$results = @()
for ($run = 1; $run -le $Runs; $run++) {
  $target = $Exe
  if ($Cold) {
    $copyFolder = Join-Path $OutFolder ("cold-" + [guid]::NewGuid().ToString('N').Substring(0, 8))
    New-Item -ItemType Directory -Force -Path $copyFolder | Out-Null
    & xcopy.exe /J /Q /Y $Exe "$copyFolder\" | Out-Null
    $target = Join-Path $copyFolder (Split-Path $Exe -Leaf)
  }
  $probe = Join-Path $OutFolder ("run-{0}-{1}.jsonl" -f $(if ($Cold) { 'cold' } else { 'warm' }), $run)
  Remove-Item -LiteralPath $probe -ErrorAction SilentlyContinue
  $process = Start-PerfApp $target $ProfileName $probe
  $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
  $done = $false
  while (-not $done -and [DateTime]::UtcNow -lt $deadline) {
    Start-Sleep -Milliseconds 250
    if (Test-Path -LiteralPath $probe) {
      $text = Read-PerfSharedText $probe
      $mark = $text.IndexOf('"first_history_rows"')
      $done = $mark -ge 0 -and $text.IndexOf('"t":"present"', $mark) -ge 0
    }
  }
  Start-Sleep -Milliseconds 300 # the probe drains every 100 ms
  $startUnixMs = ([DateTimeOffset]$process.StartTime.ToUniversalTime()).ToUnixTimeMilliseconds()
  Stop-PerfProcess $process.Id
  if (-not $done) { Write-Warning "run ${run}: no useful frame within $TimeoutSeconds s ($probe)"; continue }
  $summary = (& node $analyze $probe --process-start-unix-ms $startUnixMs | Out-String) | ConvertFrom-Json
  $s = $summary.startup
  $results += [pscustomobject]@{
    run = $run; exec_to_main = $s.exec_to_main; platform_created = $s.platform_created; window_opened = $s.window_opened
    first_present = $s.first_present; gateway_ready = $s.gateway_ready; first_useful_present = $s.first_useful_present
    launch_to_useful = [math]::Round($s.exec_to_main + $s.first_useful_present, 1); useful_draw_ms = $s.first_useful_draw_ms
  }
  # Kept to analyze the run again: node analyze.mjs <probe> --process-start-unix-ms <start>.
  Add-Content -LiteralPath (Join-Path $OutFolder 'runs.jsonl') -Encoding ascii -Value ('{"probe":"' + (Split-Path $probe -Leaf) + '","process_start_unix_ms":' + $startUnixMs + '}')
  if ($Cold) { Remove-Item -Recurse -Force -LiteralPath $copyFolder -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 2
}
$results | Format-Table -AutoSize | Out-String -Width 200
$sorted = $results.launch_to_useful | Sort-Object
if ($sorted) { "launch to first useful frame: median {0} ms, range {1} to {2} ms over {3} runs" -f $sorted[[int][math]::Floor(($sorted.Count - 1) / 2)], $sorted[0], $sorted[-1], $sorted.Count }
