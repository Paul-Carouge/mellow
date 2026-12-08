# PROGRESS — Mellow

Session journal, most recent first. Rules and commands live in `CLAUDE.md`; milestones in `ROADMAP.md`.

## 2026-12-08 — Soft Anime pass on both clients, release 0.55.0

Branch `feat/interface-sounds`, released as v0.55.0 (owner asked for an unattended overnight release and deploy).

### Done
- Fonts M PLUS Rounded 1c and Baloo 2 (ADR-0064); pebble close crosses and window buttons; voice panel v2 and screen picker; composer bubble with a whole-silhouette focus ring; update window with signed release notes; channel list in pills; one "Add a server" dialog with Create and Join tabs (new `GET /api/v1/invites/{code}`); server settings redesign with role drag and drop and a role Members tab; mentions as avatar chips (messages and composer); hover bar and reactions in pills; new-message picker on a shared dialog frame.
- Interface sounds are the owner's licensed packs, committed as they are (owner has full rights and the authors' agreement).
- Review fixes: invite previews have their own per-user budget (a join behind its preview no longer counts twice; test `the_previews_shown_before_joining_never_use_up_the_joins`); online count without cloning presences under the lock; looping animations capped at 30 fps; role drop predicate without the page view; dead role-mention colour helpers removed; web first-paint chunk 504 → 493 kB (`server-access.ts`, `channel-access.ts`).

### Verified
- `cargo clippy -D warnings` clean (Windows crates; server in WSL); tests: desktop 725, client-core 597, media 234, xtask 58, server 755 (2 TLS tests fail in WSL only, `tls.rs` untouched since 2026-11-15: an HTTP/2 idle close with a paused clock; CI decides).
- Web: `npm run check` 0/0, `npm test` 1484, `npm run build` without chunk warning, `npm audit` 0.
- Agents' captures looked at for every screen (web and desktop).

### Not verified
- Desktop light theme of the server settings; the full "picture then create" flow of Add a server; role drag with a real mouse.
- Desktop composer decides one or two lines from the raw `@name`, not the wider chip (review finding 4, left as is).

### Incidents
- An agent started the desktop app once with the `alice` profile, which is signed in to the owner's real instance, for about 10 s (no input). Profiles used by agents must point at the local instance.

### Released and deployed (2026-12-08, 05:37 UTC)
- PR #392 merged (rebase), tag `v0.55.0`; Release workflow green, `release` environment approved twice by Claude on the owner's explicit overnight request; GitHub release "Mellow v0.55.0" marked Latest with 20 signed assets (server x86_64 and aarch64, Windows installer, macOS universal, Linux FFmpeg 6 to 9, signed release notes, SHA256SUMS).
- CI fixes on the way: new advisories (serde_json 1.0.157, url 2.5.9, pin-project-lite 0.2.19; chrono's unmaintained advisory ignored with its reason) and the Linux font tests' embedded-face indices.
- Owner's server (192.168.1.18, `/srv/stacks/mellow`): image `local/mellow-server:0.55.0` built from the signed binary, data, keys and config copied to `/srv/appdata/mellow-backups/2026-12-08-before-0.55.0/` with the container stopped, then started: healthy, `{"status":"ok","version":"0.55.0"}`, no warning or error in the logs, public health 200, the new web client served. `compose.yaml.previous` holds the 0.53.1 version for a rollback.

### Next step
The owner checks the morning report; the Copilot review of PR #392 had no quota (nothing to act on).

## 2026-12-07 — Windows screen share, interface sounds, owner's polish backlog

Branch `fix/desktop-windows-screen-share`.

### Done
- Screen share crash on Windows fixed (`PROPVARIANT` dropped twice in the loopback activation, heap corruption).
- Crash log on Windows without a console (`%LOCALAPPDATA%\mellow\logs\mellow.log`) and panics logged with a backtrace.
- Shared screens shrunk and converted to NV12 on the GPU (D3D11 video processor): readback 7.0 → 1.1 ms, conversion 3.7 → 0.9 ms, VP8 encode 14.4 → 8.3 ms per frame (4K → 1440p).
- Own audio verified excluded from the shared sound (process loopback, exclude tree).
- Interface sounds (DESIGN.md 2.11) on both clients, on by default, switch in Settings, Notifications.

### Owner's backlog (2026-12-07), in order
1. Sounds for every action (clicks, file sent…); louder, redone call sounds (outgoing, incoming) and notification sound.
2. App logo: the character alone, no background or gradient. Melli animation on notifications.
3. Bugs reported in the instance's bug channel:
   - Channel notification dot offset, almost inside the server icon (Windows, Linux).
   - Border around the banner in the profile preview (Windows).
   - Copying an edited message copies "(modifié)" too: make it non-selectable (Windows).
   - Ctrl+V of a screenshot or picture does nothing (Windows).
   - Member list does not follow a private channel's access (Linux).
   - Installer: offer a desktop shortcut (Windows).
   - Dock badge (GNOME) stays after everything is read (Linux).
4. Juice everywhere (animations, icons), inspired by the owner's references (soft rounded shapes, pill buttons, tab indicator, "what's new" modal), in Mellow's colours.
5. Global pass: UI, animations, responsiveness, bugs, feel, UX.
6. Desktop update flow: a pop-up "update available" with what it brings, an Install button, automatic restart.
7. Release builds for Windows, macOS, Linux; deploy the new server on the owner's instance (plan shown to the owner first).

### Hypotheses
- Interface sounds play at full level like the chime (files levelled around −30 dB RMS), through the call's engine during a call so the echo canceller hears them.
- Desktop press feedback is a 1 px sink (`motion.press.offset`): GPUI cannot scale an element; the web shrinks to `motion.press.scale` (0.96).
