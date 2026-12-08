# Sounds

Sounds the clients play, shared by the web client (imported through Vite, hashed and cached for good) and the desktop client (embedded by `mellow-client-core::ringtones` and `::interface_sounds`).

| File | What | Used for |
|---|---|---|
| `ringtone.opus` | "Friendly Chime", 10 s, Ogg Opus, 48 kHz stereo | The ringtone of an incoming call ([ADR-0062](../../docs/adr/0062-private-calls.md)), looped while the call rings, from 1 January to 30 November |
| `notification.opus` | A short rising melody, 1.2 s, Ogg Opus 48 kHz mono | The message chime (DESIGN.md 2.11) |
| `ringback.opus` | A calm melody, 1.4 s, Ogg Opus 48 kHz mono | The caller's waiting tone, every 4 s while the others are rung |
| `ui-*.opus` (17 files) | Interface sounds, 0.03 to 0.6 s, Ogg Opus 48 kHz mono, about 1 KB each | Presses, switches, menus and dialogs, sending, typing and deleting, reactions, navigation, errors, screen share (DESIGN.md 2.11) |
| `ringtone-christmas.opus` | "Jingle of the Handbells", 10 s, Ogg Opus, 48 kHz stereo | The same ringtone from 1 to 31 December, by the device's local date, without a setting |

## Origin and licence
- Provided by the owner on 2026-11-15, converted to Ogg Opus from their MP3 files.
- **Licence: to be confirmed by the owner** before a release ships them: who made them, and under which terms they may be redistributed with an AGPL-3.0 project. Until then they are not covered by the repository's licence.
- Their source's metadata was removed: only the `encoder` tag remains.

## Origin and licence of the interface sounds (`ui-*.opus`, `notification.opus`, `ringback.opus`)
- From the "Cute & Cozy UI SFX Pack" by Case Portman Audio, chosen by the owner on 2026-12-07 ("Cute & Cozy, retravaillés").
- Reworked for Mellow: silence trimmed, 5 ms fades, mono, 48 kHz, levelled to about −30 dB RMS, encoded to Ogg Opus 48 kbit/s, metadata removed.
- Bought by the owner with full commercial rights; the packs' authors know of Mellow and agreed to their sounds being part of it, in this repository and in the clients (owner, 2026-12-08). They are not covered by the repository's AGPL-3.0 licence: reuse outside Mellow needs the packs' own licence.
- The typing keystrokes come from the "400 Sounds Pack", bought by the owner with commercial use allowed (owner, 2026-12-07), under the same terms.

| File | Source sound |
|---|---|
| `ui-press-1.opus`, `ui-press-2.opus` | Clicked_In_07, Clicked_In_09 |
| `ui-switch-on.opus`, `ui-switch-off.opus` | Confirm_09, Cancel_10 |
| `ui-open.opus`, `ui-close.opus` | Menu_Open_03, Menu_Close_02 |
| `ui-send.opus` | Button_Pressed_02 |
| `ui-react.opus` | Highlight_08 |
| `ui-navigate.opus` | Highlight_05 |
| `ui-error.opus` | Error_02 |
| `ui-share-start.opus`, `ui-share-stop.opus` | Confirm_02, Cancel_02 |
| `ui-attach.opus` | Unlock_04 |
| `ui-type-1.opus` to `ui-type-3.opus` | Three keystrokes cut from `keyboard_typing.wav` of the "400 Sounds Pack" (at 2.508 s, 0.463 s and 2.744 s), levelled to about −40 dB RMS: typing stays under the other sounds (owner, 2026-12-07) |
| `ui-delete.opus` | Clicked_In_08, levelled to about −38 dB RMS: Backspace, Delete and cut sound apart from keys |
| `notification.opus` | Success_08 |
| `ringback.opus` | Success_02 |

## Adding a sound
Ogg Opus, 48 kHz, as short as it can be; name it for what it is used for, list it here with its origin and licence, and import it from the code that plays it on both clients.
