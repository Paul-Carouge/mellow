# Desktop client on Windows: reference measurements (December 2026)

Phase 1 of the "total performance" iteration: measure, change nothing. Scope: the GPUI desktop
client (`crates/mellow-desktop`, binary `mellow`) on Windows 11, at commit `77a3aef2` (0.60.0)
plus an opt-in probe (`--features perf-probe`, off in every shipped build). The Linux audit of
2026-11-13 (`docs/desktop-performance-audit.md`) is the companion; its lots 1 to 4 are done.

## Summary

The client is cheap where people look: every surface answers a click within one or two
refreshes (3 to 9 ms from the button's release to the frame), scrolling 1 500 messages never
misses a 160 Hz frame on a quiet machine (p99 under 4 ms), memory does not grow over 30 minutes of
traffic, and a warm launch reaches the open channel's history in 235 ms. The costs are in the
background and in first times:

1. **The window is never idle.** Melli in the server rail draws 15.9 frames per second whenever
   the window is visible, even behind the settings sheet, and each of its frames re-renders the
   whole shell (1.4 to 2.1 ms). GPUI's Windows backend also wakes the main thread at the display
   rate (160 times a second here) to ask for a frame that is never needed. Visible and idle, the
   app uses 3.4 to 5.8 % of a core and wakes 490 to 690 times a second.
2. **Closed to the notification area, GPUI keeps its vsync thread and DirectX devices:** 160
   wake-ups a second for nothing, and each close and show cycle keeps about 19.5 MiB more private
   memory (107 to 222 MiB after six cycles).
3. **First openings stall:** the emoji picker's first opening takes 39 to 48 ms (one 39 to 41 ms
   frame, 31.5 ms of it painting colour emoji into the atlas); the first channel switch, settings
   and dialog take 10 to 13 ms.
4. **A key press costs about 3 ms to dispatch** (Escape, letters outside a text field) against
   0.02 to 0.2 ms for a click; not attributed yet.
5. **Start-up** (235 ms warm, 286 ms cold) spends 56 ms creating GPUI's platform, 53 ms creating
   the DirectX device, 26 ms in an unattributed stretch of Mellow's `start`, 33 ms creating the
   window and 15 ms in the first Present.

## Environment

- Ryzen 7 9800X3D (8 cores, 16 threads), 32 GB, Radeon RX 9070 XT, Windows 11 Pro 26200.
- Display: 3840 x 2160 at **160 Hz**, 150 % scale (144 dpi). GPUI's frame budget is 6.25 ms.
- Window: 1800 x 1200 physical pixels, the Perf Atelier guild, `#perf-big` open.
- Server: the shared local test instance (WSL 2, `127.0.0.1:8080`, mellow-server 0.60.0 release).
- Data (`tools/perf/desktop/seed.mjs`): 4 authors, 21 text channels; `#perf-big` holds 1 500
  varied messages (Markdown, code blocks, quotes, lists, links, emoji, spoilers, headings) with 4
  pictures of 1200 x 800 near its end, the 19 `salon-NN` 15 messages each; 180 more messages came
  in during the 30-minute run.
- Builds (`CARGO_TARGET_DIR=target-perf-desktop`): `release` (what people build), `dist` (what
  `release.yml` ships: fat LTO, one codegen unit, `cargo build --profile dist -p mellow-desktop`),
  and `release --features perf-probe` (the measured build).
- Load: other agents built in parallel for part of the session. Every time below was taken again
  at the end on an idle machine (no `rustc` running, checked before and after); earlier loaded
  numbers are marked "(loaded)". Counters (frames, wake-ups, bytes) do not depend on load.

## Method

- **Probe** (`crates/mellow-desktop/src/perf_probe.rs`, feature `perf-probe` = `gpui/profiler`):
  with `MELLOW_PERF_PROBE=<file>`, JSON lines of start-up milestones and of GPUI's foreground
  journal, drained every 100 ms on its own thread (the main thread never wakes for it): every
  drawn frame (duration, layout, prepaint, paint, invalidations), every presented frame, input
  dispatches with their duration, actions, views whose own phase took 0.5 ms or more, foreground
  task polls of 0.1 ms or more with their spawn location, and per 100 ms the number of frame
  callbacks that drew nothing. All of it exists on Windows in `gpui-pre` 0.3.11: the journal is
  recorded by the platform-independent `Window` code, task polls by the Windows dispatcher
  (`gpui-pre-windows` `dispatcher.rs:95`); the display's refresh interval is reported, the
  frame signal time is too. A probe build also keeps loopback sessions, as debug builds do, so a
  release-optimised build can be timed from launch to a signed-in history.
- **"Present"** is when GPUI's `Present` call returned, roughly one refresh before the picture
  reaches the screen. "Input to frame" is from GPUI's dispatch of the input that acts (a click's
  button release, a key's press) to that present; the posting script adds under 1 ms before it.
- **CPU, wake-ups, memory** (`tools/perf/desktop/sample.ps1`): `NtQuerySystemInformation`
  (process and per-thread kernel + user time, CPU cycles, context switches = wake-ups, working
  set, private bytes, private working set), checked against `Get-Process`; thread names from
  `GetThreadDescription`. No sampling profiler: WPR needs administrator rights.
- **Input** (`input.ps1`): `PostMessage` to the measured window only (mouse, wheel with screen
  coordinates, keys, characters), so nothing reaches another window and focus never moves.
  Limit: posted keys do not update `GetKeyState`, so shortcuts with Ctrl cannot be driven.
- **Start-up** (`startup.ps1`): the time from process creation (`Process.StartTime`) to `main`
  comes from the probe's precise wall clock; then milestones to the first frame presented after
  the open channel's rows were built. "Cold" copies the executable with unbuffered I/O
  (`xcopy /J`) to a new path before each run, so none of its pages are in the file cache and
  Windows has no prefetch trace for it. Without administrator rights the standby list cannot be
  flushed: system DLLs, the GPU driver and DirectWrite's font cache stay warm. A real first
  launch after a reboot is slower than "cold" here.

## Reference

Commands are relative to the repository; `bin\` is `target-perf-desktop\bin` (copies of the three
builds). Ranges are min to max; medians of 5 unless said otherwise.

| Metric | Value | Command |
|---|---|---|
| Launch to first useful frame, warm | **235 ms** (230 to 261) | `tools/perf/desktop/startup.ps1 -Exe bin\mellow-probe.exe -ProfileName perf-desk -Runs 5` |
| Same, cold executable | **286 ms** (263 to 358) | add `-Cold` |
| Same, loaded machine (LTO link running) | 636 ms (559 to 996) | same, during a `dist` build |
| Process creation to `main` | 16 ms warm (16 to 26), 20 ms cold (18 to 23) | same |
| Memory after sign-in, `#perf-big` open (release) | working set 81 to 85 MiB, private bytes 108 to 116 MiB, private working set 30 to 34 MiB, 30 to 32 threads | `scenario-memory.ps1 -Exe bin\mellow-release.exe` |
| Memory after visiting 10 channels | private bytes +5 to +7 MiB over the state before (175.2 MiB release, 190.9 MiB `dist`, both after one close and show), private working set +4 MiB | same |
| Memory after 30 min, one message every 10 s | private bytes 175.0 to 180.1 MiB (+5), working set 87.9 to 66.0 MiB (trimmed by Windows); no growth | same (`soak-NN` rows) |
| Memory per close-to-tray and show cycle | **+19.5 MiB private bytes** each (106.8 to 222.5 MiB after 6), private working set flat (26 to 29 MiB) | `scenario-reopen.ps1 -Exe bin\mellow-release.exe` |
| CPU, visible and idle, 60 s | **3.4 to 5.8 % of a core** (7 samples), 490 to 690 wake-ups/s (main thread 231 to 351, `VSyncProvider` 160 to 176) | `scenario-memory.ps1`, `sample.ps1` |
| CPU, closed to the notification area, 60 s | 0.16 to 0.21 %, **160 wake-ups/s** (all `VSyncProvider`), main thread 0.1/s | same |
| CPU, minimized, 60 s | 1.0 to 2.3 % (3 runs), 370 to 450 wake-ups/s; once 11.7 % (see "Open questions") | same |
| CPU, idle with the settings sheet open, 40 s | 4.6 to 5.7 % (Melli keeps drawing behind it) | ad-hoc, `sample.ps1` |
| `dist` build, visible idle / closed / minimized | 4.7 % / 0.16 % / 1.0 % | `scenario-memory.ps1 -Exe bin\mellow-dist.exe -SoakMinutes 0` |
| Frames drawn while nothing changes, 30 s | **15.9 per second** (479 and 480), all Melli; 160 frame callbacks per second that draw nothing | `scenario-interactions.ps1 -Exe bin\mellow-probe.exe` (`summary-idle-start.json`) |
| Frames while minimized / closed, 30 s | 3 / 1 to 2 | same |
| Idle frame (Melli) | 1.39 to 2.11 ms p50, 3.0 ms p99; `DuskShell` render 0.67 to 0.94 ms of it | same |
| Scrolling 400 notches up then down at 60 per second | 160 frames/s, draw p50 2.0, p95 2.9, p99 3.7, max 5.9 ms; **0 over 6.25 ms** | same (`summary-scroll-up.json`) |
| Scrolling 2 000 notches to the channel's start (32 s, 20 history pages) | 5 150 frames, p50 2.06, p95 3.42, p99 3.92, max 5.44 ms; 0 over 6.25 ms; no foreground task of 1 ms or more. Second run: p50 3.46, p99 5.14, max 8.57, 9 of 5 131 over budget | same (`summary-scroll-to-start.json`) |
| Hover sweep over the channel list | 122 frames/s, p50 1.14, p99 2.94 ms; each hover animates about 130 ms (20 frames) | same (`summary-hover-start.json`) |
| Click to frame: channel switch | 5.8 to 8.2 ms (median per run; first switch 12.7 ms, one 10.2 ms frame) | same (`summary-all.json`, `inputs`) |
| Click to frame: user settings | 8.2 to 8.6 ms (first 13.4 ms) | same |
| Click to frame: emoji picker | 8.8 to 12.2 ms; **first opening 39.5 to 47.6 ms** (frame of 38.6 to 40.7 ms, paint 31.5 ms) | same |
| Click to frame: server menu | 5.5 to 6.8 ms | same |
| Right click to frame: message menu | 3.0 to 5.8 ms | same |
| Click to frame: "Create channel" dialog | 7.2 to 7.8 ms (first 11.6 ms) | same |
| Escape to frame (closing any of them) | 5.7 to 8.5 ms, of which **the key's dispatch 2.9 to 4.0 ms** | same |
| Wheel to first frame | 5 to 9 ms | same |
| Shown again from the notification area | 46 to 66 ms from the second launch to the frame (window rebuilt in a 20 to 30 ms task) | same (`show-again` mark) |
| Restored from minimized | 11.5 ms to the first frame | same |
| `release` executable | 77 790 208 bytes (74.2 MiB); PDB 27 MB | `cargo build --release -p mellow-desktop` |
| `dist` executable (shipped) | **70 372 352 bytes (67.1 MiB), -9.5 %**; PDB 9.5 MB | `cargo build --profile dist -p mellow-desktop` |
| Windows installer (0.60.0, published) | **20 331 541 bytes (19.4 MiB)**, Inno Setup LZMA2 ultra64 | `gh release view v0.60.0 --json assets` (Inno Setup is not installed here) |
| Build time from scratch | release 5 min 46 s, dist 14 min 7 s (both loaded) | |

### Start-up, step by step (medians from `main`, warm / cold)

| Milestone | Warm | Cold | Step |
|---|---|---|---|
| `platform_created` | 56 | 52 | `gpui_platform::application()`: OLE, DirectWrite factory and system font collection, the platform's hidden window, the drag-and-drop helper |
| `platform_ready` | 109 | 99 | DirectX 11 device, vsync thread, GPUI's run loop, then `start` |
| `session_created` | 114 | 136 | `gpui_component::init`, embedded fonts, key bindings, the session (2 to 8 ms together, cold 37) |
| `voice_installed` | 140 | 159 | **26 ms** (22 cold): quit handlers, the notifier's observer, `install_voice`; not split yet |
| `window_requested` | 146 | 169 | push-to-talk, calls, self-update, language, menus, tray |
| `platform_window_created` | 179 | 198 | the window, its swap chain and DirectComposition visual (33 ms) |
| first draw | 179 | 199 | 1.6 ms warm, 15 ms cold (code paged in) |
| first present | 194 | 243 | the first `Present` (15 ms warm, 29 cold) |
| `gateway_ready` | 195 | 244 | the stored session and the WebSocket ran in parallel |
| first useful present | 213 | 268 | the history rows built and drawn |
| plus process creation | +16 | +20 | |

## Causes found in the code

| # | Cause | Where | Effect measured |
|---|---|---|---|
| 1 | Melli in the rail animates at 15 frames/s "while it can be seen" (owner's choice, DESIGN.md 2.10); it is drawn, so it keeps asking for frames, behind the full-window settings sheet too. | `components/melli.rs:1997`, `:2096`; `shell/server_rail.rs:367` | 15.9 frames/s idle; 14.8 frames/s with settings open |
| 2 | A frame for Melli re-renders the whole shell: GPUI marks every ancestor of a notified view dirty (`gpui-pre` `window.rs:2476` `mark_view_dirty`), so `MainWindow` and `DuskShell` render on each Melli frame; only the conversation and Friends slots are cached views. | `shell/conversation_sheet.rs:349`; `shell/mod.rs:1347` | `DuskShell` request_layout 0.67 to 0.94 ms of each 1.4 to 2.1 ms idle frame; 22 to 34 ms of main thread per second |
| 3 | GPUI's Windows vsync thread runs `DwmFlush` at the display rate as long as the platform is windowed, whether a window is open, visible or dirty, and calls `RedrawWindow` on every window each time; each `WM_PAINT` then runs DirectManipulation's update and GPUI's frame request, which finds nothing to draw. | `gpui-pre-windows` `platform.rs:446` to `:505`, `events.rs:1353` to `:1393` | 160 wake-ups/s of `VSyncProvider` in every state; 160 frame callbacks/s on the main thread while visible; minimized (no frame callback) 1.0 to 2.3 % against 3.4 to 5.8 % visible |
| 4 | Closing to the notification area destroys the window but leaves GPUI windowed: DirectX devices and the vsync thread stay. GPUI 0.3.11 has `App::request_windowing(WindowingRequest::Headless)` (no window may be open), which stops vsync and releases the devices, and `Windowed(..)` to come back. | `background.rs:79` to `:106`; `gpui-pre` `app.rs:1360`; `gpui-pre-windows` `platform.rs:422` to `:443`, `:631` | 160 wake-ups/s and about 110 MiB private bytes while closed |
| 5 | Each close and show keeps about 19.5 MiB of committed memory that is never touched again (private working set flat): resources of the destroyed window (swap chain, DirectComposition, atlases) not released, or kept alive from the app. Not located yet. | window rebuilt in `background.rs:149` (`open_main_window`), show request `lib.rs:161` | +19.5 MiB per cycle, 6 cycles measured |
| 6 | Colour emoji are rasterized into GPUI's atlas on the main thread the first time they are painted; the picker's first page paints about 70 at once. | `emoji_picker.rs:1010` (the list), GPUI's paint phase | first opening frame 38.6 to 40.7 ms, paint 31.5 ms |
| 7 | GPUI's DirectWrite text system builds the system font collection with `checkForUpdates = true`, which asks for an immediate check of installed fonts. Part of the 56 ms platform creation; its share was not measured. | `gpui-pre-windows` `direct_write.rs:201` | at most 56 ms |
| 8 | Key presses cost about 3 ms in GPUI's dispatch (Escape, letters outside a text field), mouse input 0.02 to 0.2 ms and Backspace in the composer 0.25 to 0.45 ms. Not attributed: key-binding matching over the dispatch path is the first suspect; the interface sound played on closing is resampled on the main thread (`interface_sounds.rs:130`) but that is well under a millisecond. | GPUI `dispatch_key_event`; `interface_sounds.rs:63` | 2.9 to 4.0 ms per press (n = 20) |
| 9 | Work in `start` between the session and the voice, before the window is requested; everything there is lazy on reading, so the cost is elsewhere in those four calls. | `lib.rs:116` to `:120` | 26 ms warm |
| 10 | The member sheet clones the whole guild and every member it lists on every render. Not measurable with 5 members (sheet closed in these runs); the Linux audit's lot 5. | `shell/member_sheet.rs:112`, `:117` | none here |

Checked and fine: no foreground task of 1 ms or more while scrolling, switching channels or
opening surfaces (except the window rebuilt from the notification area, 20 to 30 ms); history
pages apply without a long frame; 0 lost journal entries; hard faults near 0 after start; 160
frames per second while scrolling at 60 notches per second (frames follow the display); the second and later
openings of every surface take one frame of 2.5 to 7.5 ms.

## Candidate gains, ranked

Gain is per user-visible effect; cost is work (S under a day, M a few days, L more); risk is the
chance of breaking something. **Owner** marks a decision for the owner.

| Rank | Change | Gain | Cost | Risk |
|---|---|---|---|---|
| 1 | When the window closes to the notification area, `cx.request_windowing(Headless)`; `Windowed` again before reopening it (cause 4). Check that notifications, the tray and self-update need no window. | Closed: 160 to about 0 wake-ups/s, DirectX devices and their memory released; may also end the per-cycle growth (cause 5) | S | M (reattach path, device loss, tests) |
| 2 | Stop Melli's frames while it is covered (settings sheet, full-window surfaces) and while the window is inactive for a while (cause 1). **Owner**: whether Melli may rest when the window is not focused or after some idle time, or animate at 10 frames/s; today's rule is "animated while it can be seen". | Idle visible: 15.9 to 0 frames/s, about 2 to 3.5 % of a core; settings open: same | S | L |
| 3 | Find and fix the memory kept per close and show (cause 5): compare private bytes with the GPUI window's renderer dropped by hand, check `MainWindow`'s entities are released. | 19.5 MiB per cycle for people who live in the notification area | M | M |
| 4 | GPUI's Windows vsync on demand: run the vsync thread only while a window is dirty or animating, and skip `RedrawWindow` for clean windows (cause 3). Upstream first; vendoring `gpui-pre-windows` like `gpui-pre-wgpu` (ADR-0059) needs an ADR. **Owner** (a second vendored GPUI crate). | Visible idle: 160 main-thread wake-ups/s and an estimated 1 to 2 % of a core; scales with refresh rate (240 Hz displays pay more) | L | M |
| 5 | Warm the emoji atlas after start-up, at idle (paint the picker's first page off screen once, or rasterize the most used emoji through the text system) (cause 6). | First emoji picker opening 40 to under 10 ms | S to M | L (a few MiB of atlas) |
| 6 | Start-up: split the 26 ms of cause 9 with two more milestones, then open the window before what does not draw (push-to-talk, calls, self-update, the tray); measure `checkForUpdates = false` upstream (cause 7). | 30 to 60 ms of 235 (13 to 25 %) | S (Mellow), M (upstream) | L |
| 7 | Profile the 3 ms key dispatch (cause 8) with WPR on a machine where it can run, or with GPUI's action timings around `dispatch_key_event`. | About 3 ms of latency and CPU per key press | M | unknown |
| 8 | Make `DuskShell` cheap to re-render: the navigator, the rail and the sheet headers as cached views (cause 2; the Linux audit's lot 5). | 0.7 to 0.9 ms of every shell frame (Melli, hovers at 122 frames/s, live traffic); scales with big servers | M | M |

## Open questions

- Once, the minimized window used **11.7 % of a core** for 60 s (main thread 747 wake-ups/s,
  private bytes 224 MiB), after a close, a show and a minimize, while a `dist` link ran. Three
  later runs gave 1.0 to 2.3 %. Not reproduced; a 10-minute minimized run with the probe would
  show whether GPUI draws while minimized in some state.
- The 160 frame callbacks per second have a cost that could not be separated from Melli's
  frames: no state is visible without Melli. A build with Melli still (`is_still`) would split
  them.
- `hdrhistogram` 7.6.0 (MIT or Apache-2.0, through `gpui/profiler`) entered `Cargo.lock`; it is
  compiled only with `perf-probe`. `cargo deny` is not installed on this machine: CI checks it.

## Reproducing

Everything above runs from `tools/perf/desktop` (see its README): `seed.mjs` once per instance,
then `startup.ps1`, `scenario-interactions.ps1`, `scenario-memory.ps1` and `scenario-reopen.ps1`,
with `analyze.mjs` and `samples-table.mjs` for the numbers. Results land in
`%LOCALAPPDATA%\mellow-perf\runs`. Compare counters first: frames, presents, wake-ups, private
bytes. Repeat any time 5 times and check that no build runs (`Get-Process rustc`).

## After (phase 3, branch `perf/desktop-idle`)

Same machine, same instance and data, measured on 2026-12-10 with no build running (checked
before each run). `before` is `bin\mellow-probe.exe` and `bin\mellow-release.exe` of phase 1
(0.60.0 plus the probe), `after` the same profiles built from this branch. The machine was faster
than in phase 1 for both builds (warm launch 160 to 176 ms instead of 235): compare the columns,
not with the tables above. Medians of 5 unless said otherwise.

| Metric | Before | After | Command |
|---|---|---|---|
| Frames at rest, in front, 30 s | 454 (15.0/s, Melli) | 454 (unchanged: Melli plays in front) | `scenario-idle.ps1 -Exe bin\mellow-probe-after.exe` (`summary-front.json`) |
| Frames at rest, in the background (visible, not focused), 30 s | 480 (15.9/s) | **0** | same (`background`) |
| Frames at rest, user settings open, 30 s | 450 (15.0/s) | **0** | same (`front-settings`) |
| CPU and wake-ups in the background, 30 s | 4.0 % of a core, 488/s | **0.05 to 0.1 %**, 357 to 366/s (main 184 to 190, `VSyncProvider` 162 to 165) | same, `samples.jsonl` |
| CPU with the settings open, 30 s | 4.8 %, 486/s | **0 to 0.26 %**, 358 to 376/s | same |
| Closed to the notification area, 30 s | 0.26 %, **170 wake-ups/s** (160 `VSyncProvider`), 104 MiB private bytes, 32 threads | **0 %, 10 wake-ups/s (no `VSyncProvider`), 19 MiB private bytes, 12 threads** | same (`closed`) |
| Shown again, in front | 163.5 MiB private bytes | 118.7 MiB | same (`shown-again-front`) |
| Private bytes over 6 close and show cycles (release) | 107.6 to 217.6 MiB (**+18 to +20 MiB a cycle**) | 124.7, then 122.7 to 123.6 MiB (**flat**) | `scenario-reopen.ps1 -Exe bin\mellow-release-after.exe` |
| Emoji picker, first opening, input to frame (3 runs) | 36.4, 42.6, 45.6 ms (longest frame 32 to 43 ms) | **10.1, 12.5, 7.3 ms** (longest frame 6.2 to 10.9 ms, as a later opening) | ad hoc: `activate`, wait 8 s, click `EmojiButton` (`input.ps1 -Log`), `analyze.mjs --inputs` |
| Memory the emoji atlas takes | +9.3 MiB private bytes at the first opening | +8.4 MiB about 3 s after the shell opens, then +2.6 at the opening | same, `sample.ps1` |
| Launch to first useful frame, warm (two series) | 162.8 and 175.8 ms | **143.6 and 147.4 ms** (-12 to -16 %) | `startup.ps1 -Runs 5` |
| Same, cold executable | 285.7 ms | **257.8 ms** (-10 %) | add `-Cold` |
| `session_created` to `window_requested` (warm, 5 runs) | 22 to 36 ms | **0.11 to 0.17 ms** | probe milestones |
| Scrolling 400 notches up then down, in front (2 runs each) | 1 056 frames, p50 1.95, p99 3.14 / 3.15 ms | 1 056 to 1 058 frames, p50 1.94, p99 2.92 / 2.95 ms | ad hoc: `activate`, then `wheel` as `scenario-interactions.ps1` |

What changed, by cause:

- **Melli (causes 1 and 2), the owner's decision of 2026-12-09**: Melli plays exactly as before
  while the window is in front, and rests, asking for no frame, while the window is not the active
  one (in the background, minimized, closed: GPUI's activation, followed by an observer per Melli),
  while its host says it is covered (the rail's Melli under the settings sheet or the media viewer,
  `Melli::covered`, which replaces the still pose the media viewer used to show), and while the
  messages scroll (the conversation's scroll handler; the shared ticker postpones due frames to
  250 ms after the last scroll). Melli keeps its own clock, which stands still while it rests and
  moves at most 150 ms a frame, so it plays on from the frame it stopped on. A state that changes
  while it rests shows at once, and no chime starts. A Melli whose host changes what it shows is
  drawn in the same frame (it was drawn at its next tick before, up to 67 ms later).
  The pause while scrolling has **no measurable effect** on scroll frames (the shell is drawn on
  every scroll frame anyway); it is kept because the owner asked for it.
- **Closed to the notification area (causes 4 and 5)**: on Windows, the window's close by the
  system (its button, Alt+F4, the taskbar, `WM_CLOSE`) destroyed the `HWND` before GPUI released
  the window, so GPUI's `RevokeDragDrop` failed (`DRAGDROP_E_INVALIDHWND`, logged as
  "Invalid window handle") and OLE kept GPUI's drop target, which holds the whole window: its
  swap chain, atlases and its reference to the DirectX devices, 19.5 MiB a cycle. Mellow now
  removes the window through GPUI first (`on_window_should_close`, as the band's close button
  already did), and GPUI revokes, then destroys it. With nothing left holding the devices,
  `request_windowing(Headless)` once no window is open now releases them and stops the vsync
  thread; `Windowed` attaches them again before the next window opens. Headless without the first
  fix made things worse (+59 MiB and 16 threads a cycle: each leaked window kept a whole device
  alive). One `ERROR` line per close remains from GPUI ("handling active status change for window
  …: window not found", its deactivation arriving after the window is gone), against five before.
- **Emoji atlas (cause 6)**: the picker's first page (recent emoji first, about 100 emoji) and
  the preview's emoji are painted once, transparent, 8 a frame every 100 ms, starting 3 s after
  the shell opens (`EmojiAtlasWarmUp`, in `main_window.rs`); a window that draws nothing (minimized)
  waits.
- **Start-up (cause 9)**: the 20 ms were `GraphicsCaptureSession::IsSupported` (Windows.Graphics.Capture
  loaded to know whether screens can be shared), asked when the voice was installed; it is now asked
  on a background thread and read only when a call shows its share button. The notification area
  icon (4.3 ms) is added after the window opens instead of before.

Not done, and why:

- GPUI's vsync wake-ups while a window is visible (cause 3: 160 main-thread wake-ups a second for
  frame callbacks that draw nothing) need a change inside `gpui-pre-windows`: a second vendored
  GPUI crate is the owner's decision. They are the bulk of the 357 to 380 wake-ups a second left
  in the background, minimized and settings states (no CPU measurable on this machine).
- Cached views for `DuskShell`'s stable regions (cause 2): with Melli resting outside the front,
  the shell re-renders at rest only in front, 15 times a second as before; not attempted (risk on
  focus, hover and tab order, for 0.7 to 0.9 ms a frame).
- The 3 ms key dispatch (cause 8) and GPUI's platform and DirectX start-up (cause 7, 36 + 40 ms of
  the warm launch) were not touched.
- **Upstream** (Zed's `gpui_windows`): revoke drag and drop in `WM_DESTROY` (or before
  `DestroyWindow` in the close path), so a window closed by the system is released; then Mellow's
  `on_window_should_close` can go.
