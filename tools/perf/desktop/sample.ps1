# CPU, wake-ups and memory of a measured Mellow over a window of time.
# sample.ps1 -ProcessId <pid> [-Seconds 60] [-Label idle-visible] [-Out file.json]
# Prints one JSON object: CPU % of one core (user + kernel), cycles, context switches per second
# (wake-ups) for the whole process and its five busiest threads by name, working set, private
# bytes, private working set, threads, handles and hard faults at the end.
param([Parameter(Mandatory)][int]$ProcessId, [double]$Seconds = 60, [string]$Label = '', [string]$Out)
. (Join-Path $PSScriptRoot 'common.ps1')
Assert-PerfProcess $ProcessId

$first = [PerfNative]::Sample([uint32]$ProcessId)
if (-not $first) { throw "process $ProcessId is gone" }
$clock = [Diagnostics.Stopwatch]::StartNew()
Start-Sleep -Milliseconds ([int]($Seconds * 1000))
$last = [PerfNative]::Sample([uint32]$ProcessId)
$elapsed = $clock.Elapsed.TotalSeconds
if (-not $last) { throw "process $ProcessId ended during the sample" }

$before = @{}
foreach ($t in $first.Threads) { $before[$t.Id] = $t }
$threads = foreach ($t in $last.Threads) {
  $b = $before[$t.Id]
  $switches = if ($b) { $t.ContextSwitches - $b.ContextSwitches } else { $t.ContextSwitches }
  $cpu = if ($b) { ($t.User100ns + $t.Kernel100ns) - ($b.User100ns + $b.Kernel100ns) } else { $t.User100ns + $t.Kernel100ns }
  [pscustomobject]@{ id = $t.Id; name = [PerfNative]::ThreadName($t.Id); wakeups_per_s = [math]::Round($switches / $elapsed, 2); cpu_ms = [math]::Round($cpu / 1e4, 1) }
}
$cpu100ns = ($last.User100ns + $last.Kernel100ns) - ($first.User100ns + $first.Kernel100ns)
$switchesTotal = ($threads | Measure-Object wakeups_per_s -Sum).Sum
$result = [ordered]@{
  label = $Label
  seconds = [math]::Round($elapsed, 2)
  cpu_percent_of_one_core = [math]::Round(100 * $cpu100ns / 1e7 / $elapsed, 3)
  cpu_ms = [math]::Round($cpu100ns / 1e4, 1)
  megacycles_per_s = [math]::Round(($last.CycleTime - $first.CycleTime) / 1e6 / $elapsed, 2)
  wakeups_per_s = [math]::Round($switchesTotal, 1)
  busiest_threads = @($threads | Sort-Object wakeups_per_s -Descending | Select-Object -First 6)
  working_set_mib = [math]::Round($last.WorkingSet / 1MB, 1)
  private_bytes_mib = [math]::Round($last.PrivateBytes / 1MB, 1)
  private_working_set_mib = [math]::Round($last.WorkingSetPrivate / 1MB, 1)
  threads = $last.Threads.Count
  handles = $last.Handles
  hard_faults_during = $last.HardFaults - $first.HardFaults
}
$json = $result | ConvertTo-Json -Depth 4 -Compress
if ($Out) { Add-Content -LiteralPath $Out -Value $json -Encoding utf8 }
$json
