# 0066. Voice fidelity first: RNNoise limited, gain capped, no DTX, a bitrate per voice channel

- Status: Accepted
- Date: 2026-12-08
- Amends: [ADR-0030](0030-voice-channels-with-an-sfu-in-the-server-binary.md) (Opus settings), [ADR-0031](0031-voice-processing-and-rnnoise-in-the-web-client.md) (RNNoise and the automatic gain)

## Context
The owner found voices cut and noisy. The offline voice bench (`docs/voice-quality-bench.md`, real recordings, scored against the clean voice) found the causes: full RNNoise cut 8.3 % of speech segments and lost 7 dB at word starts; the automatic gain, unbounded, moved inside words and peaked at 0 dBFS; Opus DTX dropped the quiet starts and ends of words (with the same chain, 5.1 % of a clean voice cut with DTX, 0.4 % without); 32 kbit/s cost a clean voice 0.3 PESQ-WB against 64. The owner listened to the bench's second page and approved the recommended chain on 2026-12-08, after rejecting the first page's stronger suppression as destroying the voice.

## Decision
- **RNNoise lowers noise by at most 10 dB**: its output is mixed with its own input, lined up in time, `0.684 x RNNoise + 0.316 x input`. Desktop: one 10 ms frame of delay. Web: 992 samples (20.7 ms), the worklet's latency (RNNoise's 480 plus 512 of buffering in `@sapphi-red/web-noise-suppressor` 0.4.1), measured by correlation.
- **The desktop's automatic gain runs after RNNoise, capped at 12 dB and starting at 6 dB** (AGC2's adaptive digital controller). The web keeps the browser's own gain control ahead of the worklet; its levelling is not changed here.
- **No DTX**: the SFU's answer asks `usedtx=0`, the desktop's offer and encoder too. Every participant sends 50 packets a second, silence included.
- **A bitrate per voice channel**: `Channel.bitrate`, bits per second, 24 000 to 128 000, 64 000 by default (`NULL` in the database, migration 0047). Managers set it (`PATCH /channels/{id}`, audited). The SFU's answer carries it as `maxaveragebitrate` on Opus's `a=fmtp` lines, which browsers encode at; the desktop sets its encoder from the channel, also during a call. Private calls use the default.
- Not changed: the gate (the manual gate cut words in the bench; automatic sensitivity stays the default), no de-esser (the voice's octaves are already within 0.3 dB of the clean voice), complexity 9, no DeepFilterNet (brighter, 30 ms more, 7.6 MB; a possible opt-in later).

## Consequences
- A voice keeps its words whole and its level; what remains of the noise is the original noise, 10 dB lower (about 18 dB under the voice), without musical noise.
- Upload per speaker goes from about 21 kbit/s (32 kbit/s with DTX) to 64 kbit/s, and the SFU forwards 50 packets a second per participant in silence too: for 16 voices, about 1 Mbit/s down per listener at the default. The SFU's bounds on what a participant sends (voice: 120 packets and 70 kB a second) already allow 128 kbit/s.
- The setting exists on the web only until the desktop opens voice channel settings (M3 step 7); the desktop follows whatever the channel says.
- A bitrate changed during a call reaches the desktop at once; browsers take it from the answer, so at their next join (the web does not renegotiate for it).
- Opus's payload type is the offer's (Chrome's 111, Firefox's 109): the answer's `maxaveragebitrate` goes on every Opus `a=fmtp` line, found by its `a=rtpmap`.
- Without DTX, packets no longer mean someone speaks. A receive slot is kept only by voiced packets and only a voiced packet takes a silent speaker's slot (ADR-0030's 16 slots per listener stay enough beyond 16 people); a voice must stand over the fixed -50 dBov threshold and 12 dB over the speaker's own background (lowest recent level, climbing 2 dB a second), or a noisy room would keep the speaking ring lit.
- Older clients ignore `bitrate`; older desktop apps keep 32 kbit/s with DTX until they update.
