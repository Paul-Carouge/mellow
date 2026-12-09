# Desktop client measurements (Windows)

Scripts behind `docs/performance/2026-12/desktop.md`, kept so every "after" is measured the same
way as the "before". Windows PowerShell 5.1 and Node 22 or later; no administrator rights.

Safety rules the scripts enforce:
- only `perf-*` profiles (`MELLOW_PROFILE`), whose preferences must point at a loopback instance;
- only processes they started (`%LOCALAPPDATA%\mellow-perf\pids`);
- input is posted to the measured window (`PostMessage`): no focus change, no cursor move, nothing
  reaches another window, so the computer stays usable and no other Mellow is touched;
- seed state (throwaway local tokens) lives in `%LOCALAPPDATA%\mellow-perf`, never in the repository.

## Builds

```powershell
# Git Bash on this machine first: source dev/winenv.sh (MSYS2 make, NASM, CMake)
$env:CARGO_TARGET_DIR = 'C:\Users\<you>\Documents\mellow\target-perf-desktop'
cargo build --release -p mellow-desktop                        # what people run day to day
cargo build --profile dist -p mellow-desktop                   # what release.yml ships (fat LTO)
cargo build --release -p mellow-desktop --features perf-probe  # the measured build
```

`perf-probe` (`crates/mellow-desktop/src/perf_probe.rs`) turns on GPUI's `profiler` feature and,
when `MELLOW_PERF_PROBE=<file>` is set, writes JSON lines: start-up milestones (`main`,
`platform_created`, `platform_ready`, `components_ready`, `fonts_registered`, `session_created`,
`quit_handlers_installed`, `voice_installed`, `services_installed`, `window_requested`, `platform_window_created`,
`window_opened`, `gateway_ready`, `first_history_rows`), every drawn frame (duration, layout,
prepaint, paint, invalidations), every presented frame, input dispatches, actions, views whose own
phase took 0.5 ms or more, foreground task polls of 0.1 ms or more with their spawn location, and
per 100 ms the count of frame callbacks that drew nothing. The journal is drained on its own
thread, so the main thread never wakes for the probe. A perf-probe build also keeps loopback
sessions (like debug builds) so launches can be timed signed in; it is never shipped.

Copy each build aside (`bin\mellow-release.exe`, `bin\mellow-dist.exe`, `bin\mellow-probe.exe`):
the three share the target directory.

## Seed (once per instance)

```powershell
node tools/perf/desktop/seed.mjs            # about 15 minutes: the server's message limits
```

Accounts `perf-viewer`, `perf-author-b`, `-c`, `-d` and `perf-ticker` (password
`mellow-perf-password-1`), guild "Perf Atelier" with `general`, `perf-big` (1 500 varied
messages and 4 pictures near its end) and `salon-01` to `salon-19` (15 messages each). Resumable.

## Sign a profile in

```powershell
. tools/perf/desktop/common.ps1
$p = Start-PerfApp bin\mellow-probe.exe perf-desk $null   # a perf-probe build keeps the session
Invoke-PerfSignIn $p.Id                                    # sizes the window, signs in as perf-viewer
Invoke-PerfInput $p.Id click @{ X = 200; Y = 200 }          # opens #perf-big, the channel launches reopen
Stop-PerfProcess $p.Id
```

Release and `dist` builds never keep a loopback session: the scenarios sign them in on each
launch. `input.ps1 <pid> shot -Path x.png` takes the window's own pixels at half size (double the
picture's coordinates for `click`).

## Measurements

The scenarios write under `%LOCALAPPDATA%\mellow-perf\runs`. The coordinates they click are in
`common.ps1` (`$PerfSpots`, an 1800 x 1200 window at 150 % scale): check them with a `shot` after
a layout change.

| What | Command |
|---|---|
| Launch to first useful frame, warm (`perf-desk` signed in once with the probe build) | `tools/perf/desktop/startup.ps1 -Exe bin\mellow-probe.exe -ProfileName perf-desk -Runs 5` |
| Same, cold executable | add `-Cold` (unbuffered copy to a new path: no cached pages, no prefetch trace) |
| Frames, CPU and wake-ups at rest: in front, in the background, settings open, minimized, closed, shown again | `tools/perf/desktop/scenario-idle.ps1 -Exe bin\mellow-probe.exe` (about 4 minutes; `summary-<state>.json`, `samples.jsonl`) |
| Idle frames, input to frame for every surface, typing, hover, scrolling, closed, minimized | `tools/perf/desktop/scenario-interactions.ps1 -Exe bin\mellow-probe.exe` (about 4 minutes; `summary-*.json`) |
| CPU and wake-ups visible, closed, minimized; memory after 10 channels and over 30 min of traffic | `tools/perf/desktop/scenario-memory.ps1 -Exe bin\mellow-release.exe` (signs in itself; about 36 minutes; `-SoakMinutes 0` for the states only) |
| Memory across close-to-tray and show cycles | `tools/perf/desktop/scenario-reopen.ps1 -Exe bin\mellow-release.exe -Out reopen.jsonl` |
| One CPU, wake-ups and memory sample | `tools/perf/desktop/sample.ps1 -ProcessId <pid> -Seconds 60 -Label <name> [-Out file]` |
| Live traffic | `node tools/perf/desktop/ticker.mjs --minutes 30 --every 10` |
| Read a probe file | `node tools/perf/desktop/analyze.mjs probe.jsonl --inputs inputs.jsonl [--between <inject> <inject>] [--from ms --to ms] [--process-start-unix-ms ms]` |
| Samples as a table | `node tools/perf/desktop/samples-table.mjs samples.jsonl` |
| Drive a window by hand | `input.ps1 -ProcessId <pid> -Action click\|rclick\|move\|wheel\|key\|type\|close\|minimize\|restore\|activate\|deactivate\|mark\|shot ... [-Log inputs.jsonl -Name <label>]` |

In `analyze.mjs`'s `inputs`, `dispatch_to_first_present_ms` is the input-to-frame time: from
GPUI's dispatch of the acting input (a click's release, a key's press) to the first frame
presented after it. Melli plays only while GPUI takes the window for the foreground one: posted
input never moves focus, so `activate` (a posted `WM_ACTIVATE`) puts it in front and `deactivate`
in the background. A launched window is in front only if Windows gave it the foreground.

Reading the numbers: times are wall clock and move with the machine's load (other builds); the
counters (frames, presents, wake-ups, cycles, bytes) do not, and are what to compare. "Present" is
when GPUI's `Present` call returned, about one refresh before the picture reaches the screen.
