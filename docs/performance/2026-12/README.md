# Performance pass, December 2026

The owner's "Performance totale" iteration (2026-12-09 and 10): measure every layer first, then
apply the gains with the best gain for their risk, each measured before and after, without
removing a feature, a visual comfort or an animation. Released in 0.61.0 "Light Steps".

Each lane has its own report with its method, baseline, causes (file:line) and ranked candidates:

| Lane | Report | Tools |
|---|---|---|
| Server and network | [server.md](server.md) | `tools/mellow-bench` (Rust), `query_report` (ignored test) |
| Web client | [web.md](web.md) | `tools/perf/web` (Node, raw CDP, `npx lighthouse@12.8.2`) |
| Desktop client (Windows) | [desktop.md](desktop.md) | feature `perf-probe`, `tools/perf/desktop` (PowerShell, Node) |
| Voice and video | [media.md](media.md) | `video_codec_bench`, `opus_cost_bench`, `tools/perf/media` |

Machine: Ryzen 7 9800X3D (16 threads), 32 GB, RX 9070 XT, Windows 11, 4K at 160 Hz; the server in
WSL 2 (Ubuntu 24.04), where every thread hop costs 5 to 15 times more than on bare metal: compare
before and after on this machine only. Timings were repeated (3 to 5 runs, median) and runs that
overlapped with builds are marked in the lane reports; counters (frames, requests, bytes,
statements) do not depend on load.

## Before and after

### Voice and video
| Metric | Before | After | How |
|---|---|---|---|
| Watched 1080p screen (web), first picture after the share click | 2 271-2 589 ms | 70-122 ms | `web_call.mjs`, 3 to 4 runs |
| Same, full size | 2 764-9 346 ms | 122-185 ms | same |
| Packets lost in those local calls | 0 | 0 | same |
| Desktop VP8 screen, SSIMULACRA2 over the first 5 s, 1080p / 1440p text | 65.4 / 64.6 | 71.4 / 70.6 | `video_codec_bench vp8` |
| Same, 1080p / 1440p video window | 68.1 / 65.7 | 70.4 / 68.3 | same |
| 1440p share's first second vs the server's budgets | over (h 1.68-1.89 MB > 1.25; 1.9-2.2 MB > 1.5 per sender) | within (2 MB, 3 MB) | same |
| Join a call (web): click to ICE connected / first audio packet | 230-330 / 360-440 ms | unchanged | `web_call.mjs` |
| Voice chain (echo, RNNoise, AGC) per 10 ms | 99.5 µs | unchanged | `opus_cost_bench --features voice-lab` |
| VP8 encode per 1080p screen picture (CPU) | 14.4-14.7 ms | unchanged (see ideas: GPU H.264) | `video_codec_bench` |

### Server (interleaved A/B, `dist` builds, `scripts/ab.sh`, 3 rounds)
| Metric | Before | After |
|---|---|---|
| History pages/s, p50 | 1 096, 14.6 ms | 2 864, 5.6 ms |
| CPU per history page | 3 241 µs | 2 402 µs |
| Guild reads/s | 1 815 | 3 765 |
| Member list (501) reads/s | 1 128 | 1 596 |
| 100 sends/s behind 16 readers: send p50 | 12.5 ms | 8.7 ms |
| Same: history readers | 1 014 /s | 1 761 /s |
| 145 msg/s to 500 sockets: last client p99, slowest delivery | 41.1, 81.7 ms | 19.0, 26.0 ms |
| SQL statements: history page / send / search | 16 / 20 / 20 | 11 / 15 / 15 |
| Bytes of a desktop start | 109 kB | 32 kB (gzip) |
| Identify, user in 28 guilds / READY size | 38 ms / 368 kB | unchanged (ideas) |
| Memory at rest after the campaign | 240 MB | not re-measured |

### Desktop (Windows)
| Metric | Before | After |
|---|---|---|
| Warm start to the first useful frame (2 series of 5) | 162.8 / 175.8 ms | 143.6 / 147.4 ms |
| Executable "cold" start | 285.7 ms | 257.8 ms |
| Unfocused window: frames in 30 s / CPU | 480 / 4.0 % | 0 / 0.1 % |
| Settings open: frames in 30 s / CPU | 450 / 4.8 % | 0 / 0.26 % |
| Foreground at rest: frames in 30 s | 454 | 454 (Melli, unchanged by choice) |
| Window closed to the tray: wake-ups/s, private bytes, threads | 170, 104 MiB, 32 | 10, 19 MiB, 12 |
| Six close/reopen cycles, private bytes | 107.6 -> 217.6 MiB | 124.7 -> 123.4 MiB |
| Emoji picker first opening | 36.4-45.6 ms | 7.3-12.5 ms |
| Scroll 400 notches, frame p99 | 3.14 ms | 2.92 ms (noise) |
| Memory after 30 min with a message every 10 s | 81-85 MiB working set, flat | not re-measured |
| Shipped executable (`dist`) / installer | 70.4 MB / 20.3 MB | unchanged |

### Web
| Metric | Before | After |
|---|---|---|
| Cold start: requests / KiB | 60 / 741.1 | 21 / 535.0 |
| Fonts at a cold start | 288.2 KiB | 247.4 KiB (WOFF2) |
| Lighthouse phone, signed-in: score (FCP / LCP) | 57 (4 441 / 6 696 ms) | 63 (3 435 / 5 113 ms) |
| Lighthouse phone, sign-in page: score (CLS) | 68 (0.155) | 84 (0) |
| Lighthouse PC, signed-in: score (CLS) | 98 (0.089) | 98 (0.089, the "Connecting…" bar: ideas) |
| Start to the latest message, phone x4 / PC | 1 105 / 289 ms | 1 002 / 280 ms |
| Whole-history scroll at CPU x4: frames over 16.7 ms | 75 | 18 |
| Emoji picker opening: longest frame | 166.7 ms | 83.3 ms |
| Mascot animations running during a scroll / under settings | 25 / 21 | 4 / 0 |
| ResizeObservers created typing 20 characters | 20 | 0 |
| Heap over 40 minutes | no leak | not re-measured |

### Host (owner's server, applied 2026-12-10 with the owner's approval)
`/etc/sysctl.d/91-network-latency.conf`: `net.core.default_qdisc = fq`,
`net.ipv4.tcp_congestion_control = bbr` (module loaded by `/etc/modules-load.d/tcp-bbr.conf`),
`tcp_slow_start_after_idle = 0`, `tcp_notsent_lowat = 16384`; the same TCP settings in the Caddy
container (`sysctls` in `/srv/stacks/proxy/compose.yaml`, the previous file kept as
`compose.yaml.before-network-tuning-20261210`), since a container's network namespace keeps the
kernel defaults. Every site answered as before. Not measured from outside (no remote client).
