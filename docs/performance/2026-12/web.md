# Web client performance baseline (2026-12)

Phase 1 of the "total performance" iteration: **measure, change nothing**. Every figure below
comes from a script in `tools/perf/web/` (commands in its README) run against a local instance,
so the same scripts give the "after" figures. Commit measured: `77a3aef2` (0.60.0).

## Method

- **Instance**: `~/inst-webperf` in WSL (`Ubuntu-24.04`, mirrored networking), `127.0.0.1:18082`,
  release build of `mellow-server --features web-client` from this commit (`web/dist` built
  with `npm ci && npm run build`), link previews off (no outbound fetch), voice on (UDP 50082).
  HTTP/1.1, no TLS: the browser opens at most six connections, so the 60 startup requests queue
  more than behind an HTTP/2 proxy.
- **Data** (`seed.mjs`, REST only): 3 accounts; server "Perf Lab", 6 categories, 24 text and 2 voice
  channels; `general` with 540 messages (520 seeded: Markdown, code blocks, quotes, links, emoji,
  spoilers, headings, lists, 1 reply in 9, 4 pictures of 0.8 to 1.6 Mpx, a text file and a
  Markdown file, reactions; 20 more from a trial run); 15 messages in 11 other channels; the live
  channel `evenements`, which takes the traffic of `network.mjs` and `memory.mjs`; two direct
  conversations. The reader is `perf.ana`, signed in by her session cookie.
- **Browser**: Playwright's `chrome-headless-shell` 143.0.7499.4 driven over raw CDP (Node 26
  WebSocket), a fresh profile per run (cold cache unless said otherwise), dark scheme.
  Desktop = 1440×900 at DPR 1, CPU ×1. Phone = 390×844 at DPR 3, touch, Android user agent,
  CPU ×4 (`Emulation.setCPUThrottlingRate`). No network throttling except in Lighthouse.
- **Lighthouse** 12.8.2 with `--throttling-method=devtools` (mobile: 4× CPU, 150 ms RTT,
  1.6 Mbit/s; desktop preset: no CPU slowdown, 40 ms RTT, 10 Mbit/s), attached to a browser that
  already holds the session cookie (`--disable-storage-reset`): the simulated mode does not model
  the WebSocket (see `docs/development-notes.md`).
- **Statistics**: median (min–max) of N runs, N = 3 for Lighthouse, 5 elsewhere, 1 for the
  40-minute memory run. Counters (bytes, requests, nodes, heap, frames) are preferred to times.
- **Machine**: Windows 11, Ryzen 7 9800X3D (16 threads), 32 GB. Other agents were compiling
  during the first pass; the timing figures in this document come from the **final pass**, run
  when nothing else of this task was running (see "Final timing pass" for the load at the time).

## Reference table

Timing rows are from the final pass (see its last section for the machine's load); byte, request,
node and heap counts do not depend on load. "Phone" = CPU ×4 emulation, "desktop" = CPU ×1.

| Metric | Value | Command |
|---|---|---|
| Lighthouse performance, phone, signed-in shell | **49** (46–55) | `lighthouse.mjs` |
| — FCP / LCP / TBT / CLS / Speed Index | 4 522 / **6 968** / 537 ms / 0.001 / 5 810 ms | `lighthouse.mjs` |
| Lighthouse performance, phone, sign-in page | 68 (67–68) | `lighthouse.mjs` |
| — FCP = LCP / TBT / CLS / Speed Index | 4 527 / 22 ms / **0.155** / 3 519 ms | `lighthouse.mjs` |
| Lighthouse performance, desktop, signed-in shell | 98 (98–98) | `lighthouse.mjs` |
| — FCP / LCP / TBT / CLS / Speed Index | 146 / 204 / 14 ms / **0.091** / 273 ms | `lighthouse.mjs` |
| Lighthouse performance, desktop, sign-in page | 100 | `lighthouse.mjs` |
| — FCP = LCP / TBT / CLS / Speed Index | 111 / 0 ms / 0.000 / 159 ms | `lighthouse.mjs` |
| INP, desktop scenario | 64 ms (48–72); page's main-thread part 33 ms | `interactions.mjs` |
| INP, phone scenario | 1 928 ms (typing step, see below); 272 ms without it | `interactions.mjs` |
| Start → newest message shown, desktop / phone (no network throttling) | 300 / 1 409 ms | `bundle.mjs` |
| Main thread at start: script / style / layout, desktop | 91 / 107 / 41 ms | `bundle.mjs` |
| Main thread at start: script / style / layout, phone | 575 / 380 / 212 ms | `bundle.mjs` |
| Cold start: requests / bytes on the wire | 60 / **741 KiB** (fonts 288, JS 248, RNNoise 112, CSS 56, sounds 33) | `network.mjs` |
| Warm start: requests / bytes | 60 (53 from cache) / 6.6 KiB | `network.mjs` |
| Sign-in page: requests / bytes | 49 / 441 KiB | `lighthouse.mjs` |
| JS loaded at start / executed | 889 KiB / 405 KiB (46 %) | `bundle.mjs` |
| First-render set named by `index.html` | 26 files, 1 483 KiB raw, 281 KiB brotli | `bundle.mjs` |
| Gateway `ready` / reconnection / per message received | 9.3 KiB / 0.1 KiB and 0 HTTP / 0.3 KiB + 1 `PUT read-state` | `network.mjs` |
| JS heap after GC: start / 543 rows loaded | 7.2 MiB / 35.5 MiB | `memory.mjs`, `scroll.mjs` |
| Heap, nodes, listeners per message received | 47.3 KiB, 59 nodes, 10 listeners; no leak over 40 min | `memory.mjs` |
| Scroll, frames over 16.7 ms: desktop ×1 / desktop ×4 / phone ×4 | 0 / 73 / 14 (of ~3 300–3 900) | `scroll.mjs` |
| Idle desktop: compositor frames | **60 per second** (mascot), main thread 24.5 ms a minute | `animations.mjs` |
| Idle phone: compositor frames / main thread | 0 / 53 ms a minute | `animations.mjs` |
| Emoji picker opening, desktop | 179 ms of layout, 183 ms frame | `animations.mjs` |
| Channel switch, phone: style per switch / dropped frames | 137 ms / 3 long frames | `animations.mjs` |

For comparison, the 0.58.0 session measured the phone shell at 64 with the same throttling on a
lighter seed (a few hundred short messages, no code blocks or pictures): this seed's content pulls in all
seven font files and more rows.

## What ships and what starts

### Assets (`bundle.mjs`)

| type | files | raw KiB | gzip KiB | brotli KiB |
|---|---|---|---|---|
| js | 84 | 2074.1 | 613.3 | 518.8 |
| ttf | 8 | 782.0 | 364.4 | 312.7 |
| css | 15 | 642.3 | 82.2 | 60.3 |
| opus (interface sounds, already compressed) | 22 | 636.1 | – | – |
| wasm (RNNoise, plain and SIMD) | 2 | 302.6 | 224.1 | 214.6 |

Largest files: `index.css` 618.7 KiB raw / 55.3 br (first render), `index.js` 481.8 / 110.7
(first render), `video-compression.worker` 450.1 / 91.0 (mediabunny, lazy), `client.svelte`
118.5 / 26.4 (first render), `fr` 115.3 / 30.6 and `en` 98.7 / 26.6 (one of them at start),
`ServerSettings` 98.3, `UserSettings` 80.1 (lazy), `i18n` 57.8 / 19.8 (Svelte runtime + strings
loader, first render), `Icon` 50.5 / 11.2 (every icon path, first render, 100 % executed).
`index.html` names 26 files (entry, 22 modulepreloads, the stylesheet, the startup guard and the
Regular font): 1483 KiB raw, 281 KiB brotli.

The sourcemapped build (`--attribute`) puts in `index.js`: 145.8 KiB of compiled Svelte templates
and runtime calls without a mapping, then `ChatPane` 20.8, `ChannelSidebar` 19.7, `Composer` 16.2,
`Shell` 15.9, `MessageItem` 15.9, `FriendsPane` 10.0, `MessageList` 9.7, `MessageSearchField` 7.2,
`AudioPlayer` 7.0, `context-menus` 6.7, `PollCard` 5.4 KiB. Everything heavy that is not on the
first screen is already lazy (41 `import()` sites, most through `LazyComponent`): settings, dialogs, call view,
pickers, video compression, RNNoise's loader.

### Files fetched by a signed-in start (cold cache, `network.mjs`)

60 requests, **741 KiB on the wire** (5/5 runs identical), of which:

| kind | requests | KiB | notes |
|---|---|---|---|
| fonts (TTF, brotli) | 7 | 288.2 | Regular, Medium, Bold, ExtraBold, Italic (M PLUS), Baloo 2, Source Code Pro (98.9 alone): the seeded content uses them all |
| scripts | 27 | 247.9 | `index.js` 114.2, `client.svelte` 27.9, `en` 28.1, `i18n` 21.1, `Icon` 12.3; 18 files under 3 KiB |
| fetch | 24 | 147.3 | RNNoise SIMD wasm 111.5, 17 interface sounds 33.3, `/api` and `index.html` again (update check) |
| stylesheet | 1 | 56.1 | 633.6 KiB decoded |
| document | 1 | 1.6 | |

Warm start (reload, HTTP cache): 60 requests, 53 from cache, **6.6 KiB** on the wire. Gateway
`ready`: 9.3 KiB in 2 frames, no WebSocket compression negotiated (`Sec-WebSocket-Extensions`
absent). Static assets are brotli (precompressed, ADR-0019); `GET /channels/{id}/messages` is gzip
(15.3 KiB → 2.3 KiB); the other JSON answers (`/users/@me` 175 B, `/members` 404 B) are not
compressed. `GET /api/v1/gifs/settings` answers 404 when GIFs are off.

### Coverage and main thread at start (`bundle.mjs`, 5 runs)

Only 46 % of the 889 KiB of JavaScript loaded at start runs before the shell is ready + 1.5 s
(desktop; 42 % on the phone): `index.js` 38 %, `client.svelte` 17 % (voice session code),
`calls` 9 %, `soundboard` 9 %, `checklists` 8 %. The stylesheet: 75 % of its bytes belong to rules
that matched (the token blocks count as used).

Start without network throttling (final pass, 5 runs, `Performance.getMetrics` until the newest
message shows + 1.5 s):

| | desktop ×1 | phone ×4 |
|---|---|---|
| navigation → newest message shown | 300 ms (282–316) | 1 409 ms (1 092–1 483) |
| main-thread tasks | 300 ms (285–318) | 1 352 ms (1 062–1 439) |
| script | 91 ms (86–100) | 575 ms (435–639) |
| style recalculation | 107 ms (101–109) | 380 ms (313–422) |
| layout | 41 ms (39–45) | 212 ms (174–224) |
| JS heap / DOM elements | 7.9 MiB / 1 284 | 7.6 MiB / 750 |

Style recalculation is a third of the desktop start and 28 % of the phone's.

CPU profile of the phone start (CPU ×4, sampled; scratch script): `index.js` 376 ms self,
`i18n.js` (Svelte runtime) 340 ms, `custom-emoji.js` 92 ms (48 ms in its module body),
`client.svelte.js` 41 ms. A trace of the same start finds 10 layouts (269 ms) and the largest,
**211 ms over 857 layout objects, forced** from `MessageItem.svelte:324`, plus a 31 ms forced style
recalculation from `MessageItem.svelte:328` (see causes).

## Interactions (`interactions.mjs`)

Final pass, 5 runs each, median (min–max) in ms; 0 = no Event Timing entry (under 16 ms). The
headless shell's own floor (a no-op button on an empty page): 16 ms desktop, 32 ms phone; Event
Timing rounds to 8 ms.

| action | desktop ×1 longest interaction | desktop processing | phone ×4 longest interaction | phone input delay + processing |
|---|---|---|---|---|
| switch channel → bavardage (first visit) | 48 (48–48) | 31 (28–44) | 272 (240–328) | 55 + 196 |
| switch channel → rust | 32 (16–32) | 0 | 160 (144–184) | 18 + 0 (presentation 136) |
| switch channel → general | 32 (32–48) | 0 | 168 (152–232) | 22 + 134 |
| open User settings | 32 (16–32) | 0 | 144 (136–184) | 17 + 0 (presentation 128) |
| close User settings (Esc) | 32 (24–32) | 7 | 40 (32–48) | 4 + 22 |
| close navigator (Esc, phone) | – | – | 32 (32–40) | 1 + 23 |
| open message menu (right click / long press) | 32 (24–32) | 0 | no entry (long press) | – |
| close message menu (Esc) | 24 (16–32) | 2 | 16 (16–352) | 2 + 0 |
| focus composer | 32 (16–32) | 0 | 32 (32–32) | 23 + 1 |
| type 20 characters | 32 (24–32) | 0 | **1 928 (1 920–1 936)**, see "Not explained" | 0 + 1 |
| open emoji picker | 32 (16–32) | 0 | 48 (40–56) | 34 + 6 |
| close emoji picker (Esc) | 64 (40–64) | 1 | 48 (16–48) | 0 + 7 |

- **INP desktop 64 ms (48–72)**, of which the page's own main-thread part is 33 ms (30–46):
  the rest is waiting for the headless shell's next presented frame.
- **INP phone 1 928 ms** in this scenario because of the typing step (not explained, probably the
  headless shell); without it the worst interaction is the first channel switch, **272 ms
  (240–328)**, and the worst main-thread part of any event is 250 ms (224–306). Channel switches
  cost 134 to 251 ms of processing on the phone at ×4 (the new channel is rendered within the
  click's event processing); everything else stays under 60 ms.
- The emoji picker's interaction is short (32-48 ms) because it is lazy-loaded: its 179 ms layout
  lands in a later task, outside the click's interaction, and shows as a long frame instead
  (animations below).

## Scrolling the whole history (`scroll.mjs`)

Wheel events of 100 px every 16 ms from the newest message to the history start (10 older pages
load on the way) and back down; frame intervals from a rAF loop. Final pass, 3 runs, median
(min–max):

| case | p50 / p95 / p99 ms | max ms | frames > 16.7 ms | > 33.4 ms | long tasks (total ms) | rows / elements at the end | heap after GC |
|---|---|---|---|---|---|---|---|
| desktop ×1 | 16.7 / 16.8 / 16.8 | 16.8 | 0 of 3 314 | 0 | 0 | 543 / 7 631 | 35.5 MiB |
| desktop ×4 | 16.7 / 16.8 / 33.3 | 150.0 (133.4–216.7) | 73 (65–246) of 3 447 | 11 | 11 (1 003 ms) | 543 / 7 631 | 35.5 MiB |
| phone ×4 | 16.7 / 16.8 / 16.8 | 133.4 (116.7–166.7) | 14 (13–15) of 3 873 | 12 | 11 (986 ms) | 543 / 7 097 | 35.0 MiB |

The long tasks are the older pages being mounted (about 90 ms each at ×4). Under the first pass's
background load (other agents compiling) the desktop ×4 case had 466 (275–488) slow frames, the
phone 18: the desktop pays far more per frame than the phone, as the traces show.

Diagnostics (scratch traces of 180 wheel events over loaded rows, CPU ×4, taken during the first
pass, so absolute values carry the background load; compare rows with each other):

| variant | main-thread `BeginMainFrame` | Paint | Layerize | HitTest |
|---|---|---|---|---|
| as shipped | 8 004 ms | 2 328 ms | 2 077 ms | 3 674 ms |
| rows ignore the pointer (no hover bars) | 5 435 ms | 907 ms | 1 765 ms | 3 009 ms |
| rail mascot's animations stopped | 2 398 ms | 186 ms | 263 ms | 2 756 ms (380 hit tests, 8.1 ms each) |
| phone (CPU ×4), as shipped | 1 716 ms | 98 ms | 18 ms | 1 125 ms |

`scroll.mjs --without-row-hover` (2 runs each, loaded): long tasks 29 → 20, long-task time
2 931 → 2 109 ms.

## Memory (`memory.mjs`, desktop, one 40-minute run)

| sample | JS heap used MiB (after GC) | elements | detached nodes | listeners | messages shown | posted |
|---|---|---|---|---|---|---|
| loaded (`general`, 50 rows) | 7.24 | 1 285 | 996 | 1 693 | 50 | |
| after 10 channels and back | 7.96 | 1 285 | 1 026 | 1 693 | 50 | |
| live channel open, 5 min at rest | 9.40 | 1 319 | 1 034 | 1 449 | 100 | |
| busy 10 min | 12.20 | 1 679 | 1 034 | 2 049 | 160 | 60 |
| busy 20 min | 14.92 | 2 039 | 1 034 | 2 649 | 220 | 120 |
| busy 30 min | 17.63 | 2 399 | 1 034 | 3 249 | 280 | 180 |

No leak: detached nodes stay at 1 034 (constant; probably Svelte's cached templates), heap and nodes grow only with
the rows shown, in a straight line: **47.3 KiB of heap, 59 DOM nodes (6 elements) and 10 listeners
per message**. A heap snapshot diff over 20 received messages (scratch script) gives per row about
270 arrays, 200 objects, 194 closures, 172 contexts, 88 `Map`s and 26 objects of the minified class `ui` (probably Svelte effects). The open
channel is never trimmed (`client.svelte.ts:1346`, `1400`: only other channels keep 500), so a tab
left open in a busy channel grows without bound; the whole `general` history (543 rows) holds
**35.5 MiB** of heap after GC and about 7 630 elements (`scroll.mjs`).

## Network per event (`network.mjs`, 5 runs, identical)

- Reconnection (the page's socket closed): resumed, **0 HTTP requests**, 0.1 KiB each way.
- Per message received in the open channel: one 0.3 KiB gateway frame, plus **one
  `PUT /read-state` per message** when messages come 1.5 s apart (1 s coalescing,
  `client.svelte.ts:99`).

## Idle and animations (`animations.mjs`)

Final pass, 5 runs each, median (min–max).

Idle, 60 s after the shell settled:

| | desktop ×1 | phone ×4 |
|---|---|---|
| main-thread tasks | 24.5 ms (16.5–**3 884**) | 53.0 ms (47.2–57.5) |
| style recalculations / layouts | 0 (0–**3 629**) | 3 (3–3) |
| requestAnimationFrame callbacks, timers | 0 rAF, gateway heartbeat only | 0 rAF, 4 timeouts |
| running animations | 21 (the rail mascot's) | 0 |
| compositor frames drawn in 10 s | **600 (600–601)** | 0 |
| paints in 10 s | 0 (0–**1 200**) | 0 |

The desktop never rests: the mascot keeps the compositor at 60 frames a second. In one run in
five (in both passes) its animations ran on the main thread instead, at 60 style recalculations,
layouts and paints a second, 3.9 s of main-thread work a minute, with nothing else running
(`document.getAnimations()` lists only the mascot's 21 animations).

Animated actions, the 700 ms after the input (frames counted by a rAF loop of the script):

| action | max frame interval ms | main thread ms per frame | style ms | layout ms | long animation frames |
|---|---|---|---|---|---|
| desktop: open User settings | 16.8 (16.8–116.7) | 2.09 | 22.1 | 5.5 | 0 (0–1) |
| desktop: close User settings | 16.8 | 1.25 | 16.5 | 3.3 | 0 |
| desktop: **open emoji picker** | **183.4 (183.3–200.0)** | 8.31 | 16.5 | **178.9 (175.0–196.0)** | 2 |
| desktop: close emoji picker | 16.8 | 1.39 | 14.2 | 3.5 | 0 |
| desktop: switch channel | 16.8 | 2.35 | 22.5 | 7.1 | 0 |
| phone: open navigator | 166.6 (149.9–266.7) | 5.89 | 103.1 | 22.7 | 1 |
| phone: open User settings | 33.4 (33.3–83.3) | 4.42 | 56.4 | 10.2 | 0 (0–1) |
| phone: close User settings | 16.8 | 1.92 | 26.8 | 6.9 | 0 |
| phone: close navigator | 16.8 | 0.59 | 16.7 | 0.2 | 0 |
| phone: switch channel | 100.1 (83.4–200.0) | 4.48 | 137.3 | 19.1 | 3 |
| phone: switch back | 100.0 (99.9–116.7) | 4.62 | 118.5 | 21.3 | 2 |

Desktop dialogs and channel transitions stay at 60 frames a second with about 2 ms of main
thread per frame. On the phone (×4), opening the navigator and switching channel drop frames:
style recalculation (103 to 137 ms) is most of it.

## Causes found (file:line)

1. **The rail mascot animates forever** (`ServerRail.svelte:189` → `Melli.svelte`, 21 infinite CSS
   animations on SVG parts: float or happy-hop, jelly ×12, spin, glance, blink, blush, twinkle).
   At rest the compositor draws 60 frames a second on desktop (600 `DrawFrame` in 10 s; 0 on the
   phone, where the rail sits in the closed navigator). Whenever the main thread produces a frame
   (scrolling, hover), the animated SVG makes it repaint and re-layerize: stopping these
   animations cut a desktop scroll's main-thread frame work by 70 % (table above). In 2 idle runs
   out of 10 the animations ran on the main thread instead: 3.9 s of main-thread work a minute.
2. **Every row is a full component tree, all rows stay mounted.** 47 KiB of heap and 59 nodes per
   message; 543 rows = 35.5 MiB and about 7 630 elements; hit testing walks them (8 ms per hit test at
   ×4, two per wheel event). Not virtualised (a deliberate choice in 0.58.0, measured smooth on
   the phone), and the open channel is never trimmed (`client.svelte.ts:1346`, `1400`).
3. **Forced synchronous layout in each row's action bar effect** (`MessageItem.svelte:318-326`,
   `scrollingAncestorOf` at `:328` walks ancestors with `getComputedStyle`): it runs when the bar
   is built, so for the Tab-stop row at start (the 211 ms forced layout above, phone ×4) and for
   every row that passes under a still pointer during a wheel scroll on desktop.
4. **`getComputedStyle` on every scroll event**: `MessageList.svelte:282` reads
   `component-message-history-load-distance` through `lengthTokenInPixels` (`tokens.ts:22`, `:38`,
   two `getComputedStyle(document.documentElement)` per call), which forces a style recalculation
   whenever hover changed something. The same helper is called from 114 places.
5. **Non-passive wheel listener on the message list** (`MessageList.svelte:548`
   `onwheel={noteReaderScrolling}`): Svelte 5 makes only `touchstart`/`touchmove` attributes passive
   (`svelte/src/utils.js` `PASSIVE_EVENTS`), so the compositor waits for the main thread before
   starting each wheel scroll.
6. **Emoji picker renders the whole catalogue at once** (`EmojiPicker.svelte:351-364`, nested
   `{#each}` over every section and emoji): 179 ms of layout and a 183 ms frame when it opens on
   desktop ×1.
7. **Late fonts shift the layout**: only `MPLUSRounded1c-Regular` is preloaded
   (`vite.config.ts:33`); Bold and Baloo 2 arrive after the first paint with `font-display: swap`
   (`app.css:9-75`): sign-in page CLS 0.155 on the phone (Lighthouse names
   `MPLUSRounded1c-Bold` 0.079 and `Baloo2` 0.076), desktop shell CLS 0.091 (`Baloo2`).
8. **Startup downloads that do not serve the first screen**: RNNoise's SIMD binary (111.5 KiB on
   the wire, then `WebAssembly.compile`) after every `ready` when voice is on
   (`client.svelte.ts:705-707` → `voice-browser.ts:118-127`); 17 interface sounds (33 KiB,
   `App.svelte:37` → `interface-sounds.svelte.ts:121-137`, in idle time, also on the sign-in
   page). On the Lighthouse phone (1.6 Mbit/s) every 100 KiB is about 0.5 s of transfer competing
   with the shell's JavaScript; the shell's LCP is 100 % render delay.
9. **27 script requests at start, 18 under 3 KiB** (Rolldown's automatic chunks; no
   `codeSplitting` groups in `vite.config.ts:187`), over HTTP/1.1's six connections on this
   instance.
10. **Large style recalculations**: `index.css` is 619 KiB raw with 3 067 custom properties on
    `:root` (2 658 component tokens) and two more theme blocks (50 KiB each). Style recalculation
    is 28 % of the phone's start (380 of 1 352 ms) and a third of the desktop's (107 of 300 ms);
    it dominates the phone's channel switches (137 ms per switch at ×4) and navigator opening
    (103 ms). Hypothesis, not proven: the inherited custom properties make each recalculation
    expensive; it needs an experiment.
11. **Module-level `Intl` objects** evaluated at start: `new Intl.Segmenter` (`custom-emoji.ts:181`,
    `notifications.ts:180`), `new Intl.Collator` (`mentions.ts:190`, `member-order.ts:10`,
    `role-mentions.ts:41`); the `custom-emoji` chunk's module body takes 48 ms self time in the
    phone profile.
12. **The sign-in page loads the whole shell**: `App.svelte:5-6` imports `Shell` and
    `SignInScreen` statically: 441 KiB and 49 requests for the sign-in card (phone FCP 4.5 s).
13. **The composer's autosize attachment is rebuilt on every keystroke** (`Composer.svelte:1128`,
    `autosize.ts:8-30` reads `drafts.text` directly; Svelte re-runs an attachment when state read
    inside it changes): a new `ResizeObserver` and a forced layout per key. Typing costs 0-1 ms of
    processing per key at ×4, so this is minor.
14. Build: `vite.config.ts:49` joins `root` and `outDir`, so an absolute `outDir` breaks the
    precompress plugin; every `npm run build` prints a Rolldown `[PLUGIN_TIMINGS]` warning
    (precompression's `closeBundle` 6.8 s), against the zero-warning bar.

Not explained: (a) on the phone, in the full `interactions.mjs` scenario only, the first keydown
of the typing step waits 1.9 s for a presented frame (5/5 runs, processing 1 ms); typing alone,
after the navigator, after User settings or after the message menu shows nothing over 16 ms, so it
looks like the headless shell's frame scheduling after that sequence; check on a real phone
before acting. (b) Why the mascot's animations sometimes leave the compositor (2 desktop idle
runs in 10); the only animations running were the mascot's.

## Gain candidates, ranked

Gain is what the measurements above support; cost and risk are estimates.
"Owner" marks a choice that touches the product, the art direction or a licence.

| # | Candidate | Gain | Cost | Risk | Owner |
|---|---|---|---|---|---|
| 1 | Rail mascot: stop the idle loop after a few cycles, pause it while scrolling and when the window is hidden or unfocused, keep the motion for state changes | desktop idle: 60 → 0 frames/s (and no 3.9 s/min main-thread fallback); desktop scroll at ×4: −70 % main-thread frame work, Paint −92 % | low | low | **yes** (mascot motion, DESIGN.md) |
| 2 | Preload Baloo 2 and M PLUS Bold (both fetched at every start anyway), or metric-matched fallback faces (`size-adjust`, `ascent-override`) | CLS: phone sign-in 0.155 → ~0, desktop shell 0.091 → ~0 | low | low | no |
| 3 | Emoji picker: `content-visibility: auto` per section (with `contain-intrinsic-size`) or render sections in idle chunks | opening: 179 ms layout / 183 ms frame → a few ms | low | low (keyboard navigation reads `offsetTop`, still valid) | no |
| 4 | Message rows: build the action bar's measurement on real pointer movement only, measure in `requestAnimationFrame`; cache token lengths (invalidate on theme or font size); passive wheel listener | desktop ×4 scroll: −28 % long-task time (no-hover diagnostic) plus fewer forced recalcs; start: no forced layout mid-mount | low | low | no |
| 5 | Trim the open channel to a window (e.g. 200 rows) while the reader sits at the newest message; add `content-visibility: auto` to rows | a busy tab stops growing (47 KiB and 59 nodes per message today); hit testing and paint skip off-screen rows | medium | medium (scroll anchoring, jump to present, search jumps) | no; full virtualisation would be **yes** |
| 6 | Defer RNNoise's download and compile until voice is likely (hover or open of a voice channel, first idle minute) and the interface sounds until the first interaction | −111 KiB and a wasm compile at every start (−15 % of the cold bytes); sign-in −33 KiB | low | low (first join may wait up to the load) | maybe (join latency) |
| 7 | Group the startup chunks (`build.rolldownOptions.output.codeSplitting` groups): 27 script requests → about 5 | fewer round trips on slow links (phone Lighthouse queues 60 requests on 6 connections) | low | low (cache granularity) | no |
| 8 | Lazy `Shell` and `SignInScreen` in `App.svelte` | sign-in page: about −110 KiB brotli of JS; shell start unchanged | medium (startup guard preloads, resume flow) | low-medium | no |
| 9 | Experiment on style cost: drop unused tokens, scope component tokens to their components instead of `:root` | unknown (style is 28 % of the phone start, a third of the desktop start, 137 ms per channel switch at ×4) | medium (`cargo xtask tokens`) | medium | no |
| 10 | WOFF2 fonts (and `unicode-range` splits) | about −15-25 % of 288 KiB | low | low | **yes**: Source Code Pro has the Reserved Font Name "Source"; converting may count as a modified version |
| 11 | Lazy-create the module-level `Intl.Segmenter`/`Collator` objects | ~10 ms desktop, ~45 ms phone start (to verify) | low | low | no |
| 12 | Read states: coalesce over ~5 s in an active channel | −1 request per received message | low | low (other devices see read state later) | no |
| 13 | Gateway `permessage-deflate`, brotli for JSON (server side, `compression.rs`) | ready 9.3 KiB here, grows with members and guilds | medium | low | no (server zone) |
| 14 | Composer autosize: set up the `ResizeObserver` once, update height in a child effect | tiny | low | low | no |

Measured and fine as is: reconnection (resumed, no HTTP request), warm start (6.6 KiB), idle main
thread (about 25 ms of tasks a minute on desktop, 43 ms at ×4 on the phone; the only timer is the gateway heartbeat, 2 fires a minute; no rAF loop),
dialogs and channel transitions on desktop (≤ 2 ms of main thread per frame, no long frame),
images (`loading="lazy"`, explicit sizes, `MessageAttachments.svelte:140-146`), no memory leak
over 40 minutes.

## Final timing pass

Run from 22:59 to 23:29 (2026-12-09), after the memory run and with no other script of this task
running: `lighthouse.mjs --runs=3`, `interactions.mjs --runs=5`, `bundle.mjs --runs=5`,
`animations.mjs --runs=5`, `scroll.mjs --runs=3`. Windows CPU load sampled every 30 s
(59 samples, including the measured browser itself): median 28 %, from 0 to 100 % (other agents
were building in bursts, the first four minutes at 60-82 %). Repeated runs agree within the ranges
given; the first pass, under heavier load, gave the same picture with slower desktop ×4 scrolling.
Before/after comparisons should run both sides in one sitting with the same load.

## After: lot A, startup (2026-12-10)

Phase 3, first lot (branch `perf/web-startup`): candidates 2, 6, 7, 10, 11 and the build trap of
cause 14. Same instance, seed and scripts; "before" is the 0.60.0 binary above, "after" the same
server built with this branch's `web/dist`. Byte and request counts are identical over 5 runs on
each side. Timing rows come from one sitting that ran before, then after, on the same quiet
machine (Windows CPU load 4-43 %, sampled at each script's start and end); a first after pass
under a lighter load than the first before pass (60-100 %) is not used for timings.

| Metric | Before | After | Command |
|---|---|---|---|
| Cold start: requests / bytes on the wire | 60 / 741.1 KiB | **21 / 535.0 KiB** (−28 %) | `network.mjs --runs=5` |
| — scripts | 27 requests, 247.9 KiB | 5 requests, 223.2 KiB | `network.mjs` |
| — fonts (7 faces) | 288.2 KiB (TTF + brotli) | 247.4 KiB (WOFF2) | `network.mjs` |
| — fetches (RNNoise, 17 interface sounds, API) | 24 requests, 147.3 KiB | 6 requests, 5.9 KiB | `network.mjs` |
| — stylesheets | 1, 56.1 KiB | 2, 57.1 KiB | `network.mjs` |
| Warm start: requests / bytes | 60 (53 cached) / 6.6 KiB | 21 (14 cached) / 6.4 KiB | `network.mjs` |
| Sign-in page: requests / bytes | 49 / 441 KiB | **12 / 372 KiB** | `lighthouse.mjs` |
| Lighthouse phone, signed-in shell | 57 (56–57) | **63 (63–66)** | `lighthouse.mjs --runs=3` |
| — FCP / LCP / TBT / Speed Index | 4 441 / 6 696 / 323 / 5 628 ms | **3 435 / 5 113** / 372 / 4 470 ms | `lighthouse.mjs` |
| Lighthouse phone, sign-in page | 68 | **84 (84–85)** | `lighthouse.mjs` |
| — FCP = LCP / CLS / Speed Index | 4 469 ms / **0.155** / 3 468 ms | 3 432 ms / **0.000** / 3 048 ms | `lighthouse.mjs` |
| Lighthouse desktop, signed-in shell | 98, CLS 0.089 | 98, CLS 0.089 (unchanged, see below) | `lighthouse.mjs` |
| Lighthouse desktop, sign-in page | 100 | 100 | `lighthouse.mjs` |
| Start → newest message, phone ×4 | 1 105 ms (1 093–1 114) | **1 002 ms (983–1 007)** | `bundle.mjs --runs=5` |
| — script / style / layout, phone ×4 | 439 / 319 / 173 ms | 385 / 304 / 155 ms | `bundle.mjs` |
| Start → newest message, desktop ×1 | 289 ms (281–295) | 280 ms (278–289) | `bundle.mjs` |
| Files named by `index.html` (brotli) | 26 files, 280.9 KiB | 8 files, 335.6 KiB (two more preloaded fonts) | `bundle.mjs` |
| `Intl.Segmenter` first construction, phone ×4 | 35 ms (34–64), at every start | only for a text that may be all emoji, or a preview over 120 characters | scratch CDP script |

What changed:

- **Fonts in WOFF2** (`design/fonts/make-web-fonts.py`, `web/src/app.css`): lossless, checked
  table by table and glyph by glyph after decoding; the desktop keeps the TTFs. 14 % fewer font
  bytes; screenshots of the shell and the sign-in page (desktop 1440, phone 390) are pixel
  identical outside the animated mascot.
- **Preloads** of M PLUS Bold and Baloo 2 next to the Regular (`vite.config.ts`): the sign-in
  page's CLS is gone (0.155 → 0). The desktop shell's 0.089 is not a font: Lighthouse names the
  whole row under the shell's top bars, which moves when a bar above it (connection or
  notification permission) appears or leaves; left for a later lot.
- **One startup chunk**: a Rolldown `codeSplitting` group (`$initial` modules shared with lazy
  chunks, `minShareCount: 2`) replaces the 22 small startup chunks; the entry keeps the rest, so
  neither passes Vite's 500 kB warning. A whole-`$initial` group made one 793 kB file (warning);
  `maxSize` split it into 19 entry scripts and four stylesheets, so neither was kept. The
  group's chunk carries `ModalDialog`'s scoped styles (0.8 KiB), hence the second stylesheet.
- **RNNoise** loads when a voice channel row is pointed at or focused, when Voice settings open,
  or a minute after the shell starts (`NOISE_SUPPRESSOR_PRELOAD_DELAY_MILLISECONDS`); a join
  still waits for it up to 3 s as before. **Interface sounds** are fetched on the first press or
  key instead of the first idle moment; the first click's sound still plays (checked on the page:
  0 sound fetched before, 17 plus the played one after the first click).
- **`Intl.Segmenter`** is created lazily: jumbo-emoji detection skips texts holding a Latin
  letter (no emoji grapheme does) and previews skip texts of 120 UTF-16 units or fewer. The
  collators were left alone: three cost 1.5 ms together at ×4.
- **Build**: precompression runs on the thread pool (closeBundle 4.7 s → 1.5 s), `outDir` is
  resolved (an absolute one works), and Rolldown's plugin-timings warning is off with its cause
  written down (Svelte's compiler and Tailwind take most of every build).

Not done in this lot: candidate 8 (lazy `Shell`), see the lot's report.

## After: lot B, rendering (2026-12-10)

Branch `perf/web-rendering`, on top of lot A. "Before" is lot A's build, "after" this branch's,
measured in one sitting on a quiet machine (Windows CPU load 2-26 %); variants that drop one
change were built and measured the same way to attribute each gain.

| Metric | Before | After | Command |
|---|---|---|---|
| Scroll the whole history, desktop ×4, frames over 16.7 ms (same wheel pacing) | 75 (70–87) of 3 453 | **18 (17–19)** of 3 494 with the mascot resting; 70 (66–79) without it | `scroll.mjs --only=desktop4 --runs=3` |
| Same scroll, time to the start and back (passive wheel listener) | 30.0 + 29.6 s | **20.3 + 19.8 s** | `scroll.mjs --runs=3` |
| Same, frames over 16.7 ms counted by the page's rAF with the passive listener | 75 of 3 453 | 142 of 2 223 (see below) | `scroll.mjs` |
| Open the emoji picker, desktop: longest frame | 166.7 ms (149.9–200.0) | **83.3 ms (66.7–83.4)** | `animations.mjs --runs=5` |
| — layout in the 700 ms after the click / long animation frames | 155 ms / 1 | 161 ms / 2 (the same work, one section a frame) | `animations.mjs` |
| Idle desktop, focused tab: compositor frames in 10 s | 601 | 600 (unchanged on purpose: the mascot keeps its animation in front) | `animations.mjs` |
| Mascot's running animations: scrolling / User settings open | 25 / 21 | **4 / 0** (resting), 21 again after | scratch CDP script |
| `ResizeObserver`s created while typing 20 characters | 20 | **0** | scratch CDP script |
| Open channel while new messages arrive at its latest message | grows without bound | **stays at 500** (`MAXIMUM_CACHED_MESSAGES_PER_CHANNEL`) | Vitest (`client.test.ts`) |

What changed:

- **Mascot** (owner's decision of 2026-12-09): the rail's Melli pauses every loop
  (`animation-play-state`, so it resumes from the same frame) while the tab is hidden, the window
  has no focus, a modal panel lies over it (User settings, Server settings) or the messages scroll
  (`message-scrolling.svelte.ts`, 200 ms after the last scroll the list did not make itself). A
  closed phone navigator already runs no animation. An `IntersectionObserver` on the picture was
  tried and dropped: observing it from its first frame kept Chrome from compositing the loops
  (60 style recalculations and layouts a second at rest, 10 runs out of 10).
- **Passive wheel listener** on the message list: Chrome no longer waits for the page before
  scrolling, so the same 100 px wheel steps cover the history a third faster. The page's own rAF
  then misses more frames (142 vs 18 with the listener blocking) because it mounts the older
  pages in two thirds of the time; the scroll itself runs on the compositor. Kept, with that
  caveat: drop it if a real device shows the opposite.
- **Emoji picker** builds one section per frame, each unbuilt section holding its exact height
  (columns × row height under its heading), so the scrollbar, offsets, the category bar and
  Page Up/Down land as before (checked: identical offsets, identical screenshots); a key or a
  category click builds the rest at once. `content-visibility: auto` was tried first and skipped
  nothing in the popover's scroll container (all sections stayed rendered, no gain), and its paint
  containment cut the ring of a hovered emoji in the last row.
- **Open channel capped at 500** while the reader sits at its latest message: each new message
  (gateway or own send) drops the oldest beyond 500; reading older messages, a search or a reply
  jump (`loadHistoryUntilMessage`) stops the trimming until the list is back at the latest.
- **Composer autosize** keeps its attachment and `ResizeObserver` and refits in a child effect.

Measured and not kept: the action bar measured in `requestAnimationFrame` (start on the phone
937 vs 929 ms, layout 146 vs 142 ms: no change), skipping the bar for rows sliding under a still
mouse while scrolling (70 vs 75 slow frames: no change once the mascot rests), and caching the
history load distance token per scroll event. `content-visibility` on message rows was not tried:
the list sets `overflow-anchor: none` and keeps its own position when older pages arrive, which
estimated row heights would break. Read states (candidate 12) already coalesce over 1 s
(`READ_STATE_SEND_DELAY_MILLISECONDS`); widening it is a product choice (other devices see the read
position later). The desktop shell's CLS 0.089 is the "Connecting…" banner (36 px) leaving when
the gateway is ready: fixing it without changing what shows would need the banner to overlay the
shell or wait, as on the phone (`holdsFirstConnectionNotice`): an owner decision.

## Reproducing

`tools/perf/web/README.md`: build, instance, seed and the command for each table. The instance
used here stays in WSL at `~/inst-webperf` (seeded, stopped); start it with the `systemd-run` line of the README (the unit is transient)
and check `curl -s 127.0.0.1:18082/api/v1/health`.
`tools/perf/web/.seed.json` holds the session tokens and ids for that instance only (gitignored);
a copy sits in `~/inst-webperf/seed.json`: copy it back into a new checkout instead of seeding
the same instance twice (that would create a second server). Seeding a fresh instance writes it.
