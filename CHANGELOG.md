# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.61.0] - 2026-12-10
**Light Steps.** Mellow does the same with less: shared screens show at once and sharper, the server answers about twice as fast, the desktop and the web rest when nobody looks, and both start lighter. Nothing was removed: every feature, animation and comfort stays. Numbers before and after in `docs/performance/2026-12/README.md`. No migration, no protocol change.

### Changed
- Screen share: a watched screen shows in about 0.1 s instead of 2.3 to 2.6 s, at full size in under 0.2 s instead of up to 9 s. The server starts a new viewer on a layer that is already coming and asks browsers to start at 2 Mbit/s; its per-layer budgets fit the first seconds of a 1440p share (ADR-0037 amendment of 2026-12-10).
- Desktop screen share: text and video stay sharper in the first seconds (SSIMULACRA2 65 to 71 on 1080p and 1440p text), from a larger VP8 rate buffer for screens; cameras are unchanged.
- Server: history pages, guild and member reads about twice as fast; a page reads its polls, checklists, trackers, role menus, calls and link previews only when it has some (16 to 11 statements a page). SQLite readers follow the machine's cores (4 to 8, ADR-0024 amendment) and every connection sends without Nagle's delay, so a message reaches 500 clients with a p99 of 19 ms instead of 41.
- Desktop: the app asks the instance for gzip, so a start downloads 32 kB instead of 109.
- Desktop: an unfocused or covered window stops drawing (480 frames in 30 s to none) and Melli rests while the window is out of the foreground, under a dialog and while messages scroll (owner's choice).
- Desktop: the emoji picker opens in about 10 ms instead of 40; the window opens before Windows is asked about screen capture and the tray, about 25 ms sooner.
- Web: a cold start loads 21 files and 535 KiB instead of 60 and 741 KiB: fonts in WOFF2, noise suppression, interface sounds and word segmentation loaded when first needed, the first screen's fonts preloaded. Noise suppression is fetched as soon as a call rings or a call button is near.
- Web: scrolling the whole history drops far fewer frames (75 to 18 late frames at CPU x4), mostly because the rail mascot rests while messages scroll, the tab is hidden or the window unfocused; the wheel listener is passive, so the browser scrolls without waiting for the page. The emoji picker builds one section a frame (longest frame 167 to 83 ms), and the open channel keeps its newest 500 messages while the reader sits at the latest one, as the desktop does.
- Web: the sign-in page no longer shifts while it loads (CLS 0.155 to 0).

### Fixed
- Desktop on Windows: closing the window to the tray no longer leaks it (about 20 MiB per close and reopen), and a closed window stops waking 160 times a second (10 wake-ups a second, 19 MiB instead of 104).

## [0.60.0] - 2026-12-09
**Same Window.** The desktop app looks and behaves the same on every system: on macOS, YouTube videos play in their card and the window wears Mellow's own buttons. The member list closes from its header key, without a second cross next to the window's, the interface sounds get one volume, and a crash on deleting a conversation is gone. No migration, no protocol change.

### Added
- Settings, Sounds: one Volume slider for every interface sound, from a whisper to as recorded, on the web and the desktop.

### Changed
- Desktop on macOS: the window looks as on Windows and Linux. The traffic lights give way to Mellow's Minimise, Maximise and Close buttons at the right of the title band; Maximise fills the screen and restores, a double click on the band follows the system's setting (ADR-0071).
- Desktop: YouTube videos play in their card on macOS too, as on Windows and Linux, instead of opening the browser: H.264 pictures decoded by the system, the sound in AAC, streamed and never saved. Without yt-dlp installed (Homebrew or `~/.local/bin`), the app downloads its official macOS build once, as on the other systems (ADR-0063, ADR-0067).
- Web and desktop: the member list docked at the side has no close cross any more; the members key in the header stays lit while the list is open and closes it on a second press. The cross stays when the list floats over a call.
- Web and desktop: the YouTube player sits a little lower in its card, padded from the card's tab as on its sides.

### Fixed
- Desktop: deleting a conversation with Shift+click on its round key no longer crashes the app.
- Desktop: resizing the window from its border no longer leaves a text selection following the pointer.
- Desktop on Windows: a hand shows over the progress bar's knob and over pictures that can be dragged.

## [0.59.0] - 2026-12-09
**House Keys.** What Discord leaves to bots, built in: `/clear` purges a channel, role menus hand out roles, servers give roles on join, and private conversations can be archived or deleted from their row. On the desktop, YouTube videos play without installing anything, and four crashes and annoyances are gone. Two migrations run at start (0049, 0050).

### Added
- `/clear` ("Effacer"): moderators with Manage messages delete the last 1 to 500 messages of a channel, filtered by author, text, links, files or age, after a preview of how many will go. One moderation log entry gives the count, never the content (ADR-0068).
- Role menus: `/rolemenu` sends a card whose role buttons members press to take or give back a role, in three modes (several roles, one at a time, verification). Its managers edit, close and reopen it (ADR-0069).
- Roles on join: in Server settings, Roles, up to 10 roles every member joining through an invite gets (ADR-0069).
- A small cross on each private conversation archives it into a folded "Archived" section, greyed; it comes back with the next message, on every device. Shift+click (or "Delete conversation" in its menu, after a confirmation) deletes it for everyone with all its messages and files; in a group only its owner can, the others leave it (ADR-0070).
- Desktop: right-click a voice channel for Join or Leave, Edit channel, moving it, Copy ID and Delete, as on the web.

### Changed
- Channel permissions in the Soft Anime style on the web and the desktop: roles and members as pills with their override count, one card per permission saying what Inherit gives in this channel, and a three-notch pill (Deny, Inherit, Allow).
- Desktop: YouTube videos play in their card on Windows and Linux without installing yt-dlp: the app downloads yt-dlp's official build once, checks it against the release's SHA-256 sums and lets it update itself daily. Videos are streamed, never saved (ADR-0067).
- Self-assignable roles never carry power: a role given by a menu or on join holds no moderating permission, in the server or in any channel, and always sits below every moderating role (`@everyone` counts when it can kick, ban or manage roles). Moving such a role up, or giving power to a role below it, is refused with a clear reason.

### Fixed
- Desktop: closing a poll, checklist or progress bar dialog (Escape, Cancel or a click outside) no longer crashes the app.
- Desktop: the wheel scrolls the messages with the pointer on a message's action bar.
- Desktop: moving the window by its title bar no longer leaves a text selection following the pointer.
- Desktop: the composer's focus ring stays whole around the "Replying to" bar.
- Desktop: YouTube videos no longer stop after a second.

## [0.58.0] - 2026-12-09
**Steady Pocket.** The web client on phones holds up in a pocket: it catches up the moment it is unlocked, survives flaky networks and updates, and starts faster. No migration, no protocol change; the desktop app is unchanged.

### Added
- Web on phones: when a new version of Mellow is deployed while the page stays open, a "New version ready · Update" row offers to reload into it (never by itself, so a draft is never lost).
- Web: a startup file lost on a flaky network reloads the page once, then shows a "Try again" card instead of a blank page.

### Changed
- Web: at launch the session check and the reader's string catalogue start with the page instead of after the main code ran. Lighthouse mobile on the signed-in shell (slow 4G, CPU x4, applied for real): first paint 5.27 → 4.31 s, largest paint 6.69 → 5.83 s; simulated: performance 77 → 85, accessibility 94 → 100.
- Web: interface sounds are files of their own, fetched once the page is idle, instead of 18.6 kB of startup code.

### Fixed
- Web: back from the background (phone unlocked, app reopened), a dead connection was noticed after up to a minute (36 s measured); it now reconnects at once (0.3 s), and also checks the link when the phone switches from Wi-Fi to mobile data.
- Web: a reconnection that could not resume (the instance restarted) no longer moves the open conversation about 30 messages away from what you were reading.
- Web: call audio that iOS suspended in the background (microphone processing, voices) starts again when you come back.
- Web on iPhone: the soft keyboard no longer pushes the header off screen.
- Web on phones: the "Connecting…" bar no longer appears and disappears at each launch, moving the whole conversation (layout shift 0.107 → 0.001).
- Web: the message list's dividers and headings follow list and heading rules for screen readers.

## [0.57.0] - 2026-12-08
**Clear Voice.** Voices keep their words whole in calls on the web and the desktop: noise suppression never lowers anything by more than 10 dB, Opus no longer pauses in silences, and each voice channel has its own bitrate, 64 kbit/s by default. One migration runs at start (0047).

### Added
- Voice channels have a bitrate, 32 to 128 kbit/s (64 by default), chosen by their managers in the channel's settings on the web and recorded in the moderation log. Browsers take it when they join, the desktop at once (ADR-0066).

### Changed
- Noise suppression (RNNoise) mixes its own input back in, so it lowers noise by at most 10 dB and no longer cuts the starts and ends of words (in the voice bench, speech cut 7.3 % → 0.4 % on a clean voice, 11.6 % → 2.0 % in noise).
- The desktop's automatic gain runs after the noise suppression, capped at 12 dB, so it no longer pumps inside words.
- Opus is sent without DTX, at 64 kbit/s instead of 32: no more lost word endings, a voice closer to the microphone.
- The speaking indicator and who is heard in a full channel follow the voice over each person's background noise.
- The desktop app looks for a new version every 15 minutes instead of once a day, and offers it in its update window as before.

### Fixed
- Web: opening Friends looped in its tabs' bar (`effect_update_depth_exceeded`) since 0.55.

## [0.56.0] - 2026-12-08
**Soft Cards.** Messages, menus and lists finish their Soft Anime look on the web and the desktop: sounds, links, checklists, progress bars and polls stand on raised cards, every menu is made of pills, and conversations, members and who is typing get faces. The desktop plays YouTube and videos inside the app on Windows too. The protocol only grows; two migrations run at start (0045, 0046).

### Added
- Link previews show the site's own icon, fetched by the instance with the preview (the icon the page names, else its `/favicon.ico`), and profile links find more sites' icons (ICO files are read, the largest declared icon wins; sites without one are asked again once).
- Join a server: the invite card shows the server's icon as an admission ticket (new `GET /api/v1/invites/{code}/icons/{id}`, only to whoever holds a valid code).
- Who is typing shows their faces, and many people at once stay readable.
- Progress bars can be dragged by whoever may update them; ticking a task, voting and a new progress value play a sound once the instance took them.
- Desktop on Windows: YouTube videos and video attachments play inside the app, without ads, as on Linux.
- Every release has a name, shown as the title of the desktop's update window and of the GitHub release.
- New call sounds: the owner's Mellow ringtone and waiting tone, and their Christmas versions all December (the waiting tone has one too).

### Changed
- Sound player, link cards, checklists, progress bars (striped fill that slides, a star that sways) and polls stand on one raised card with pills; descriptions are never cut.
- Every menu (message, person, channel, server, "+", status, share, camera) is a raised card of pill rows with an icon disc; no label ends with an ellipsis.
- Direct conversations and Friends are pill rows with a red mention pip; members are small cards; settings sections have icons.
- Desktop: the composer chooses one or two lines from the real width of mention chips.

### Fixed
- Desktop: a server emoji typed or picked in the composer was sent as `:name:` text instead of the emoji (animated ones included).
- Desktop: square corners inside rounded frames: video pictures, the call tile's colour veil, still GIFs, the video player's controls, the composer's reply bar, dialog footers, the camera preview, the watched screen, the live pill's light, permission switches and the microphone meter.
- The message hover bar no longer jumps to the message above while the pointer climbs to it.
- Windows: the taskbar and shortcut icon refresh after an update.

## [0.55.0] - 2026-12-08
A softer, rounder Mellow on the web and the desktop: new fonts, pill-shaped lists and buttons with a lip, interface sounds, and an update window that says what is new. The protocol only grows (`GET /api/v1/invites/{code}`); no migration.

### Added
- Interface sounds for presses, switches, menus, sends, typing, reactions, navigation, errors and screen shares, louder call and message sounds, and a Sounds page in the settings (on by default, each group can be muted).
- "Add a server" is one dialog with Create and Join tabs. Create shows a live preview of the new server's channel list; Join reads the code in three boxes (a pasted link works, capitals and dashes optional) and shows the server's card, members and who is online before joining (new `GET /api/v1/invites/{code}`, rate limited like joins).
- Mentions show the person's avatar and display name in a chip, in messages and already in the composer once picked (`@name` is still what is typed and sent); a mention of you is apricot, roles carry their colour, @everyone a megaphone.
- Server settings: roles can be dragged into order, a role's members are listed in its own tab, and every page has a title, a sentence of help and an empty state.
- Desktop: an "update ready" window with the release's notes (signed with the release, never shown unsigned), Update and restart, or later; after a call when one is running.
- Desktop: pictures pasted from the clipboard are attached; avatars and banners are cropped before upload; a desktop shortcut is offered by the Windows installer.
- Desktop: logs go to a file on Windows, panics with their backtrace.

### Changed
- Fonts: M PLUS Rounded 1c for everything read and Baloo 2 for titles and buttons, bundled in both clients (ADR-0064).
- The channel list, settings menus, roles, reactions, the message hover bar, friends and the new-message picker use full pill rows with an icon disc and a lip, dotted rules and tabs with a sliding bar and knob; switches and fields follow, focus rings go all the way round.
- Close crosses are a dark pebble everywhere, and the desktop's window buttons match them.
- The voice panel fits on one row while sharing, with a red lamp instead of the LIVE badge; the screen picker shows windows and screens as cards.
- The composer's buttons move into a bubble above the field once the message takes several lines.
- Screen shares on Windows are shrunk and converted on the GPU: about half the time per frame at 4K.

### Fixed
- Windows: sharing the screen could crash the app (a stack blob freed twice in the sound capture).
- A private channel's member list showed members who cannot see it; a channel without overwrites now lists everyone.
- Copying an edited message no longer copies "(edited)".
- The channel's unread pill stays inside its row, clear of the server icon.
- Linux desktop: the dock badge clears once everything is read.
- The profile preview's banner keeps the card's rounded corners.

## [0.54.1] - 2026-11-15
A fix for the Linux desktop app.

### Fixed
- Desktop on Linux: 0.54.0 never connected and stayed on "Connecting…": two TLS providers were built in (the YouTube extractor brought ring beside aws-lc-rs), so rustls chose none and the network thread stopped. Mellow now picks aws-lc-rs.

## [0.54.0] - 2026-11-15
YouTube videos play right in the message card on the desktop.

### Added
- Desktop: a YouTube link card plays the video inline, with Mellow's own player (yt-dlp when installed, a built-in extractor otherwise); no window, no sign-in page (ADR-0063).

### Removed
- Desktop: the separate YouTube player window and its `mellow-player` binary.

## [0.53.1] - 2026-11-15
The tag `v0.53.0` points at a commit that still said 0.52.0 and was never released; 0.53.1 is that release.

Private calls with Mellow's own ringtones, profiles as a modal and a hover card, real link cards and a sound player, a media viewer on the desktop, role colours and icons, and sharper screen shares. Migration 0044 (call messages); the protocol only grows.

### Added
- Private calls in conversations and groups, on the web and the desktop (ADR-0062): a Call button in the header and the profile, an incoming call card everywhere with a ringtone (a Christmas version in December), Answer or Decline (Ctrl+Enter answers), a ringback tone, the call view and voice panel, a join banner and call messages ("Missed call", "Unanswered call", "Call · 12 min"). Blocks never ring nor show; ringing is rate limited per caller, conversation and callee; blocked people are muted by default in a call.
- Profiles open in a centred modal (banner, about, links, roles, member since) and preview in a card when a name is pointed at or focused, on the web and the desktop; "View profile of X" in a message's menu.
- Link cards: pages under a seal with the site's colour, YouTube as a media card (poster, title, channel, Shorts upright, start time); a sound player whose waveform is the seek bar, with speeds that keep the pitch on the desktop.
- Desktop: YouTube plays in a Mellow player window (ADR-0061; WebKitGTK with GStreamer and bubblewrap on Linux, WebView2 on Windows), a media viewer for pictures and videos (actual size, zoom, previous and next, open with the default app), video controls over the picture with keyboard shortcuts.
- Member names take their role's colour, readable on both themes; role icons before group headings, after names and after message authors.

### Changed
- Screen shares refine a still screen for a second after each change: text over a still page goes from about 50 to 62 dB at 1440p30 for 8 % more network rate (ADR-0058 amended).
- The web client loads rarely opened panels with their first use: the main chunk goes from 508 kB to 476 kB.

### Fixed
- YouTube cards had no poster when encoding outran the link preview budget: the budget now bounds the fetches only (ADR-0041 amended).
- Desktop: an avatar's initial showed through transparent pictures.
- Server tests could fail when several encrypted databases opened at once (SQLCipher's first-use setup now finishes first).

## [0.52.0] - 2026-11-14
The first Windows release of the desktop app: a one-screen installer for the current user, no administrator rights, and the same signed self-update as macOS and Linux (ADR-0060). Windows' SmartScreen asks once, the first time: "More info", then "Run anyway". No database migration and no protocol change; the server only changes its version.

### Added
- Desktop on Windows: a one-screen installer, `mellow-desktop-X.Y.Z-x86_64-pc-windows-msvc-setup.exe` (Inno Setup, per user, no administrator rights; Start menu entry, Installed apps entry, Mellow opens when it is done), in Mellow's colours with Melli, in English or French (ADR-0060). Not code-signed yet: SmartScreen asks once ("More info", "Run anyway"; see the README).
- Desktop on Windows: the signed self-update; the verified installer runs silently once Mellow quits, and "Restart to update" reopens it, never during a call.
- Desktop on Windows: the app has its icon and version information, opens no console window, and `mellow --version` prints its version.

## [0.51.0] - 2026-11-14
A desktop update: animated pictures play, an Accessibility section, channel icons, Mellow's own window frame on Linux and Windows, and fewer redraws. No database migration and no protocol change; the server only changes its version.

### Added
- Desktop: Settings → Accessibility with "Animated pictures": "Animate on hover" (avatars and server icons play while pointed at or focused) or "Always animate" (they play everywhere, even when the system asks to reduce motion), as on the web.
- Desktop: channel icons in the channel list and the chat header; a read-only channel's lock moves after its name, and a group conversation's header shows its members' pictures.
- Desktop on Linux and Windows: Mellow draws its own window frame in the Dusk style (title band, minimise, maximise and close buttons, rounded corners and shadow while floating, resize edges), and falls back to the system's frame where the desktop asks for it. macOS is unchanged.

### Changed
- Desktop draws one frame per incoming message instead of two, and a typing notice costs two frames instead of nine.
- Desktop release packages are built with full link-time optimisation: the Linux binary is 18 % smaller.

### Fixed
- Desktop: animated avatars, server icons, custom emoji and GIFs stayed on their first frame.
- Desktop: an open channel could be marked read while the friends list or the call view hid it.
- Desktop: the pins panel could miss a pin carried by an older edit.

## [0.50.0] - 2026-11-14
The desktop app now looks and behaves like the web client, starts faster and keeps running in the background on Linux and Windows; screen sharing leaves Mellow's own sound out and can run at 60 fps; the server reads twice as fast, uses less memory and delivers large READYs. No database migration; the protocol is unchanged.

**Before updating a server run by systemd:** add `Environment=MALLOC_MMAP_THRESHOLD_=1048576 MALLOC_TRIM_THRESHOLD_=2097152` to the service (see the README); the Docker image sets it. Without it the server works as before but keeps more memory after sign-ins.

### Added
- Desktop: the rail's "+" creates a server, joins one with an invite, or connects to another instance; the server header opens the server menu (invite people, create a channel or category); channel and category menus move, rename and delete.
- Desktop: the sign-in card shows which instance you sign in to, with a "Change" button; Melli, the mascot, on the Home button, the sign-in card and empty states.
- Desktop: server and channel icons with a crop dialog, and deleting a server or channel by typing its name.
- Desktop screen sharing at 60 fps when the screen moves that fast, on Linux with a hardware H.264 encoder (ADR-0058).

### Changed
- Desktop: settings, messages, composer, menus, tooltips and the chat header follow the web's design: every font weight renders (all text was drawn light), switches and choice groups show their labels, desktop row sizes, colour emoji everywhere, device lists as menus, a profile preview.
- Desktop starts faster: system fonts load in the background (first frame of a cold start 387 ms → 45 ms on Linux, ADR-0059).
- Server: SQLite reads about twice as fast, JSON answers gzipped where they hold no secret, 92 KB instead of 213 KB per idle connection, memory given back after sign-ins, a 26 % smaller binary.

### Fixed
- Desktop on Linux and Windows quit when its window closed instead of staying in the background (ADR-0056).
- Screen sharing on Linux sent the call's voices to viewers once an update had replaced the app's binary; a window's sound is now found by its process, also for Firefox and Chromium.
- Voices and sounds stuttered under a long PipeWire period (34 % silence at 2048 frames, now none).
- A server or member list whose READY passed 256 KiB could not connect (invalid_session in a loop); large READYs now arrive, within a memory budget per process and per account.
- Desktop: Tab moved nowhere on the sign-in screen; menu clicks reached the row underneath; tooltips stayed over what a click had opened; a hidden spoiler showed its emoji; invite codes with spaces were refused.

## [0.49.0] - 2026-11-13
The first release of the native desktop app, built with GPUI at parity with the web client (ADR-0051): a signed macOS app and Linux packages that update themselves. No database migration; the protocol is unchanged for the web client. The desktop app is a preview: it has not yet been tried on every system, so report what does not work.

### Added
- **Desktop app** for macOS (universal `Mellow.app`, macOS 11 or later) and Linux (x86-64 tarballs for FFmpeg 6, 7, 8 and 9, installed into your home without root; see the README's "Desktop app"). It signs in with the token in the system keychain and has the web client's servers, channels, messages and composer, rich messages (polls, checklists, progress bars, forwards, link previews, GIFs, audio and video attachments), conversations and friends, profiles and presence, notifications with a badge, context menus, search, the user, server and channel settings, voice channels with push-to-talk outside the window and the soundboard, cameras, and native screen sharing with its sound.
- The macOS app is signed with Mellow's own certificate (ADR-0055), so its camera, microphone and screen recording permissions survive updates; macOS asks once, the first time, to "Open Anyway" in System Settings. Check the certificate fingerprint in these release notes first.
- The desktop app updates itself from these releases, after checking their signature, never during a call (ADR-0057; Settings → About).
- Closing the window keeps Mellow running in the menu bar or the system tray, like Discord; a setting makes the close button quit instead (ADR-0056).
- Videos are compressed before upload in the desktop app, as in the browser.
- Voice channels accept H.264 Constrained Baseline next to VP8 (ADR-0052), which the desktop app uses for hardware-encoded screen shares on Linux.

### Fixed
- One desktop offer in about 500 repeated an m-line id and was refused by the server (the vendored `str0m` now draws unused ids).
- GIF favourites starred within the same millisecond stay newest first.

## [0.48.0] - 2026-11-05
Accounts: one unique name per account, friend codes, two-factor sign-in, richer profiles and role icons, and a remembered media volume. Database migrations 0041 (unique names and friend codes), 0042 (two-factor sign-in) and 0043 (profile links and role icons); the protocol gains `display_name` uniqueness, `friend_code`, the two-factor routes and types, `UserProfile` and role icons, all additive. `username` stays a deprecated alias of the name in API v1.

**Before updating:** sign-in now takes the account's name or its email. Where two existing accounts had the same name (whatever the capitals or accents), the oldest keeps it and the others get " 2", " 3"…; tell your members they can sign in with their email if their old username no longer works.

### Added
- Each account has one name, unique whatever the capitals or accents; you sign in with this name or your email, and renaming checks availability as you type (ADR-0048).
- Each account gets a permanent friend code (XXXX-XXXX), shown in My account and Friends, with "Add by friend code".
- Two-factor sign-in with an authenticator app (Settings → Sécurité): QR code drawn in your browser, 10 single-use recovery codes and a second sign-in step. Administrators can reset it with `mellow-server admin reset-two-factor` (ADR-0049).
- Profiles have an "About me" text and up to five links, each shown with its site's icon, fetched and cached by the server (ADR-0050).
- Roles can have an icon, a small picture or an emoji, shown next to their members' names in messages and the member list.
- Search: `from:` and `mentions:` accept quoted names with spaces (`from:"Paul Carouge"`).
- The volume and mute you set are remembered across YouTube videos, video and audio attachments and the picture viewer.

### Changed
- The "@name" line under names is gone everywhere: an account has only one name.
- The inline YouTube player is 480 px wide.

### Fixed
- YouTube's volume slider no longer closes as you move the pointer to it.

### Security
- Repeated wrong two-factor codes lock app codes for 15 minutes, doubling each time up to 24 hours, stored in the database so a restart forgives nothing; recovery codes always work. Turning two-factor on signs out your other sessions, and the Sécurité page warns you for 30 days after a wrong code.
- Per-account sign-in limits are keyed on the folded name, so writing a name with other accents or full-width letters does not get more guesses.
- Blocking someone no longer lets you read their profile; profiles are readable only by people who share a server or a conversation. Site icons are fetched by the server with SSRF guards, size and time limits, never by readers' browsers.

## [0.47.0] - 2026-11-05
Rich link embeds, smaller media, checklists and progress bars, and a full design pass of the web client. Database migrations 0039 (link preview embeds) and 0040 (checklists and progress bars); the protocol gains `LinkPreview.embed`, checklists, progress bars, their events and the `SEND_CHECKLISTS` permission, which older clients ignore. Building from source now requires cmake (libopus, ADR-0045).

### Added
- YouTube links show a clean in-message player: title and channel from YouTube's oEmbed (no more consent wall), the start time shown, Shorts in a portrait player, one player at a time. YouTube Music links get a track card with cover, title, artist and "Écouter" (ADR-0044).
- GitHub links show a banner: a repository with its owner's avatar, description, topics, language, stars, forks and licence; an issue or pull request with its state, author and dates, in Mellow's colours. When GitHub rate-limits the instance, links keep the usual card until the limit resets.
- Wikipedia links show the article's opening extract and thumbnail.
- Checklists and progress bars in messages ("/checklist" and "/progression"): members tick items and see who ticked each one; the author or a moderator edits items or updates the bar. New permission "Create checklists and progress bars", given to @everyone (ADR-0047). Polls, checklists and progress bars work in direct and group conversations.
- Messages show numbered lists, one level of nested lists and subtext (`-# small text`), and are divided by day.
- A connection bar says when you are offline, reconnecting and back online, with "Retry now" after 30 s; the sign-in screen says when your session ended and shows Mellow's own field errors.
- On touch phones the message menu opens as a bottom sheet with 48 px rows.

### Changed
- Videos are compressed in your browser before upload (H.264 MP4, up to 1080p, about four times smaller), with "Send the original"; HEVC clips become playable everywhere (ADR-0046; the page now allows same-origin workers).
- Audio attachments (WAV, FLAC and high-bitrate MP3, AAC, M4A) are stored as Ogg Opus, often 3 to 15 times smaller (ADR-0045). Safari plays them from 18.4; older versions offer a download.
- Design pass of the web client: code in Source Code Pro; neutral switches, add-server key and choice rows instead of Discord's green; one apricot action per page; neutral disabled buttons; the composer's focus ring only from the keyboard; a phone chat header that keeps the channel name whole with a "More options" menu; a shorter hover bar (Delete in More, or with Shift); readable file names and polls on narrow screens; a live header preview when renaming a server.

### Fixed
- Different links to the same YouTube video share one preview, and a message never shows the same preview twice.

### Security
- Untrusted audio is decoded under strict budgets, and only the codec its container usually holds is taken (a crafted file could otherwise make the decoder allocate gigabytes).
- Provider players are framed with a closed list of origins, `sandbox` and per-player permissions; nothing is loaded from a provider before you press play.

## [0.46.0] - 2026-11-05
A robustness, performance and compression pass after an audit of the whole project, and YouTube links that play in the message. No database migration; the protocol gains `maximum_attachment_bytes` in `READY` and the send's `nonce` in the author's own `MESSAGE_CREATE`, which older clients ignore.

### Added
- YouTube Shorts, live, embed and youtube-nocookie links play inline, from their start time (`t=`, `start=`) and inside their public playlist; Shorts play in a vertical 9:16 frame. The server follows up to five redirects (was three), so links behind YouTube's consent redirect get their card and player.
- Portrait phone videos show in a portrait player (the server reads the video's size at upload).
- The web client knows the instance's upload limit and refuses a file that is too large before uploading it.

### Changed
- Pictures are stored smaller: lossless screenshots about 5 times smaller, and pictures and previews now aim at a SSIMULACRA2 score of 80 instead of 85 (attachments about 20 % smaller, the message list about 27 % lighter), still visually close to the original (ADR-0033 amended).
- The web client downloads about 10 % less at startup: only your language, and the voice and search panels when first used.
- Faster gateway fan-out to restricted channels (about 3 times on 10 000 members), and no directory walk of attachments at each start once the move to shards is done.

### Fixed
- GIF frames with delays of 10 ms or less play at 100 ms, as in browsers.
- A reaction or poll vote whose answer was lost ends in the server's state, with no phantom vote; your own message no longer shows twice when the send's answer is lost.
- Removing a file from the tray stops its upload; a stalled upload gives up and offers Retry; a refused edit keeps your text.
- A dead gateway connection after a network change is found within 10 seconds and the session resumes.
- Editing a message removes the previews of deleted links; a slow link no longer loses the other links' previews.

### Security
- MP4, MOV and M4A uploads lose their location and other metadata (`udta`, `meta`, XMP) before anyone can download them (ADR-0038 amended).
- A client reading very slowly can no longer hold download slots for hours: each response must arrive at 30 s plus 1 s per 32 KiB, and one account holds at most 3 of the 8 attachment download slots.
- Link previews can no longer starve avatar uploads or other members: at most 4 preview jobs per member, preview pictures capped at 4 MP with their own slot, and a member who lost access to a channel no longer receives its previews (ADR-0041 amended).

## [0.45.0] - 2026-11-05
Polls in messages (ADR-0043). Database migration 0038; the protocol gains `poll` on messages and sends, the poll routes, the `MESSAGE_POLL_VOTE_ADD` and `_REMOVE` events and the `SEND_POLLS` permission, which older clients ignore.

### Added
- "/sondage" in the composer creates a poll: a question, 2 to 10 answers, one or several choices, from 1 hour to 2 weeks. Readers vote and change their vote until it ends; results show once you vote or it ends; the author can end it early; each answer lists its voters.
- New permission "Créer des sondages", given to everyone on existing servers as on Discord.

## [0.44.0] - 2026-11-05
GIFs from Klipy, with favourites (ADR-0042). Off until the instance's owner sets a Klipy key. Database migration 0037; the protocol gains `GET /api/v1/gifs/settings` and the GIF favourites routes.

### Added
- With `[gifs] klipy_app_key` in `mellow.toml`, a GIF button in the composer searches Klipy ("Search KLIPY"), shows trending GIFs and your favourites, and sends the GIF; a message that is only a Klipy GIF shows the GIF itself.
- Star GIFs in the picker to find them again (200 at most).

### Security
- Members' browsers reach Klipy directly, as Klipy's terms require: Klipy sees their address, never their account. The page's policy opens to Klipy's media hosts and to its API under the instance's own key only, and only when a key is set. The link preview fetcher never fetches Klipy's media.

## [0.43.0] - 2026-11-04
A "/" menu in the composer and formatting shortcuts. Web client only: no database migration and no protocol change.

### Added
- "/" at the start of a line lists formatting commands (headings, bold, italic, underline, strikethrough, spoiler, code, code block, quote, lists, link, shrug, tableflip), filtered as you type, each showing the Markdown it writes.
- Ctrl+B, Ctrl+I, Ctrl+U and Ctrl+Shift+X (Cmd on macOS) put marks around a selection or take them off; Ctrl+U without a selection still opens the member list.

## [0.42.0] - 2026-11-04
Links in messages get a preview, and YouTube videos play in place (ADR-0041). Database migration 0036; the protocol gains `link_previews` on messages and the `MESSAGE_LINK_PREVIEWS_UPDATE` event, which older clients ignore.

### Added
- A card under each link (up to three per message): the site, the page's title and description, and its picture, fetched once by the server for everyone. Sites see the instance's address, never its members'. Write a link as `<https://…>` to keep it without a card.
- YouTube and YouTube Music links play in the message after a click, in YouTube's privacy-enhanced player; nothing loads from YouTube before.
- `[link_previews] enabled = false` in `mellow.toml` keeps the instance from fetching any link.

### Security
- The server only reaches public addresses on ports 80 and 443 to fetch previews, never its own machine or network, with bounded time and size.

## [0.41.0] - 2026-11-04
Long code blocks fold, and every code block can be copied. Web client only: no database migration and no protocol change.

### Added
- A code block over 20 lines shows its first 12 with "Afficher tout (N lignes)"; "Réduire" folds it again.
- "Copier le code" on every code block copies its whole text.

## [0.40.0] - 2026-11-04
Roles and everyone can be mentioned (ADR-0040). Database migration 0035; the protocol gains `is_mentionable` on roles and `mention_role_ids` on messages, which older clients ignore.

### Added
- `@` in the composer now also offers the server's roles you may mention, and `@everyone`. A role mention shows as a chip in the role's colour and counts as a mention for everyone holding the role: message tint, notification and red badge.
- Role settings → Display: "Autoriser tout le monde à @mentionner ce rôle". Without it, only members with "Mentionner @everyone et tous les rôles" can mention the role; `@everyone` always needs that permission.

### Changed
- The "Mention @everyone" permission now does what it says and covers every role. A server that already granted it lets those members mention everyone and every role from this version on.

## [0.39.0] - 2026-11-03
Messages can be forwarded (ADR-0039). Database migration 0034; the protocol gains `forwarded_from` on messages and sends, which older clients ignore.

### Added
- "Transférer" in a message's menu and hover bar sends it on to up to five channels or conversations, with an optional message of your own. The forward is a copy taken at that moment, files included, marked "Transféré" with a link back to the original when you can see its channel. Forwards mention no one and cannot be edited.

### Changed
- A file shared by a forward stays on disk as long as a message holds it, and counts once in the upload quota: when the original goes, the oldest forward's author carries it.

## [0.38.0] - 2026-11-03
Videos open in the picture viewer. No database migration and no protocol change.

### Added
- "Agrandir" under a video in a message opens it large in the viewer, going on from where it was playing; the viewer moves between the message's pictures and videos with ← and →. A video reached with the arrows waits for you to press play.

## [0.37.0] - 2026-11-03
Videos and sounds play in messages (ADR-0038). No database migration and no protocol change.

### Added
- Videos (MP4, MOV, WebM) play inside the message with the browser's player, and sounds (MP3, M4A, AAC, Ogg, WAV, FLAC) in a compact player on their card; nothing loads before you press play, and starting one pauses the other. A file your browser cannot decode stays a download. Files sent before this version stay downloads.
- The instance answers byte ranges on attachments, so players can seek (and Safari can play at all).

## [0.36.0] - 2026-11-03
Pictures open inside Mellow. No database migration and no protocol change.

### Added
- Clicking a picture in a message or in the search results opens it large over the app instead of a new browser tab: the message's other pictures with the arrows (← and → too), actual size for big pictures (click the picture), download, copy link and open the original. Ctrl-click or a middle click still open it in a new tab.

## [0.35.0] - 2026-11-03
Mentions suggested as you type. No database migration and no protocol change.

### Added
- Typing `@` in the composer lists the server's members (or the conversation's people) and narrows as you type, ignoring capitals and accents; Up and Down to choose, Enter or Tab to insert the mention.

### Fixed
- Choosing an emoji suggestion with the cursor in the middle of a name left the end of the name in the message.

## [0.34.0] - 2026-11-03
Cameras in voice channels on the web (ADR-0035, ADR-0037). No database migration and no protocol change.

### Added
- A camera button in "Voix connectée", with the camera to use: your camera goes to everyone in the channel at 720p, and replaces your shared screen (or the reverse).
- A call view in the conversation's place: everyone in the channel in a grid, or one person large in the speaker view, with speaking rings, your own picture mirrored, and "Connexion trop lente" on a picture paused for your connection. Open it from your voice channel or the camera icon next to someone's name.
- Voix → Vidéo in the settings: choose your camera and try it in a preview.

## [0.33.2] - 2026-11-03
Sharp shared screens. No database migration.

### Fixed
- Watching a shared screen was pixelated and nearly unreadable: the server lowered and slowed it on links that carried it easily, following a bandwidth estimate that lagged behind a 1440p screen. Pictures now go down only when packets are actually lost, and a 1440p screen reaches its watchers at full size and 30 images per second.

## [0.33.1] - 2026-11-03
One fix for Firefox. No database migration.

### Fixed
- In Firefox, a simple right-click opened Mellow's menu and closed it at once (Firefox fires the event as the button goes down, and its release dismissed the menu): the menu now opens as the button is released.

## [0.33.0] - 2026-11-03
Screen sharing that keeps its sound and its picture: a sound source of your choice, a stream view with its own volume, and video that follows each watcher's connection (ADR-0035, ADR-0037). No database migration; the gateway gains one additive event, and clients of `v0.32.0` keep working until reloaded.

### Added
- Choose your share's sound in "Options du partage": the sound the browser's picker gives (a tab's, or the whole system's on Windows), or any sound input, such as "Monitor of …" on Linux for everything the computer plays. A help explains how to share one application's sound on Linux. Mellow tells you when a share has no sound and what to do in your browser, and warns when a microphone picked as the share's sound is heard while your voice is muted.
- Watching a shared screen: a volume for the stream (0 to 200 %, per person, apart from their voice) with mute, and whether it carries sound ("Avec son" / "Sans son"); "Ta connexion est trop lente" when the picture is paused for your connection.
- Video follows each watcher's connection: the server measures how much it can send to each person (transport-wide congestion control) and fits the cameras and screens they watch into 90 % of it and into their fair share of `[voice] video_upload_mbps`. Smaller tiles go down to a lower picture first, then pause, the large tile last, and only on a congested link: a still screen keeps its sharp picture; pictures go back up after 5 seconds with 20 % to spare. A paused tile is announced to its watcher (`VOICE_VIDEO_PAUSED`, additive), for the camera interface to come.
- When a camera or screen stops sending its larger picture (its sender's upload is short), its watchers fall back to the next smaller picture still arriving within about a second and a half, and go back up as soon as it returns.

### Changed
- `[voice] video_upload_mbps` no longer counts 10 Mbit/s per full-quality stream: it is shared among the people watching video, and each layer is costed at what it really sends (at least its target).

## [0.32.0] - 2026-11-02
The sound of shared screens (ADR-0037). No database migration; clients of `v0.31.0` keep working and share without sound until reloaded.

### Added
- Shared screens carry their sound: tick "Partager l'audio" in the browser's picker (a tab's sound in every Chromium browser, the whole system's on Windows). Only the people watching the screen hear it, at the sharer's volume; someone without the "Parler" permission shares the picture only.

### Fixed
- A burst of 1440p screen keyframes no longer cuts the sharer's voice: voice packets have their own budget (120 packets and 70 kB a second, twice that while sharing a screen's sound), apart from video's.

## [0.31.0] - 2026-11-02
Screen sharing in voice channels (ADR-0037), asked for before the camera interface. No database migration.

### Added
- Share your screen in a voice channel from "Voix connectée": 720p, 1080p or 1440p at 30 images per second, chosen on each device and changeable while sharing. People sharing show an "EN DIRECT" chip; click it to watch their screen large, in fullscreen if you like. The "Vidéo" permission decides who may share.
- `[voice] video_upload_mbps` now caps full-quality video: each full-quality stream counts 10 Mbit/s, and beyond the budget watchers get the half-size picture.

### Changed
- The full-quality video layer may carry 2560 × 1440 at up to 10 Mbit/s, and a participant sending video up to 1.5 MB/s.
- Losing the "Vidéo" permission while sharing stops the share at once, with a message.

### Known limits
- No sound from the shared tab or application yet; camera and screen cannot be shown at once.

## [0.30.0] - 2026-11-02
First half of video in voice channels (ROADMAP 16.5, ADR-0035): the server can relay cameras, but the web client cannot turn one on yet. This version migrates the database (migration 33, with the usual automatic backup); older versions refuse it afterwards.

### Added
- A "Vidéo" permission (`STREAM`), granted to `@everyone` in every server, in the role and channel permission editors: it will allow turning a camera on in voice channels.
- The server relays cameras in voice channels: VP8 simulcast in three qualities, one per watcher from the size of its tile, at most 9 cameras watched per person, 12 cameras per channel and 25 per instance. Each quality has a byte budget, silent cameras are turned off after 10 s, and keyframe requests are throttled.
- `[voice] video_upload_mbps` in `mellow.toml` (default 100); `0` turns cameras off. Other values take effect with bandwidth allocation, in a later version.
- The voice UDP socket asks the kernel for 4 MiB buffers each way and logs what it got.

### Changed
- Gateway frames from identified clients may weigh up to 52 KiB, and voice offers up to 48 KiB, to hold the video lines.

## [0.29.0] - 2026-11-02
Fixes and quick wins asked for by the owner (ROADMAP item 17). This version migrates the database (migration 32, with the usual automatic backup); older versions refuse it afterwards.

### Added
- Roles can be displayed separately: online members holding such a role are listed under its name, above everyone else, in the member list (role editor → Display).
- Avatars and banners are framed before upload: a round frame for the avatar, the profile card's 5:2 band for the banner, animated GIFs included. The server stores only the chosen part (avatars square, banners 5:2); without a choice it keeps the centred part, as clients already showed.
- User settings → Accessibility: "Always animate" plays avatars, server icons, custom emoji, banners and Melli even when the system asks to reduce motion; "Animate on hover" stays the default.
- The channel list, the member list and the search results can be resized by dragging or with the keyboard; widths are remembered on each device.
- The member list remembers, on each device, whether it was open for each server and group.
- ADR-0035 proposes video in voice channels, backed by a measured spike.

### Changed
- The soundboard's "Play for me" shows a speaker instead of headphones.
- The "You're viewing older messages" bar rests on the composer.

### Fixed
- Choosing Deny, Inherit or Allow on a permission low in the channel settings scrolled the whole settings window up and left the bottom of the screen empty; the same happened with the search results' sort choice.
- `pulldown-cmark` updated for RUSTSEC-2026-0433.

### Removed
- The Slint desktop app, its installer and its app icons (ADR-0036). None was released since 0.8.0; installed copies keep working with this server. Native clients come back after the web client.

## [0.28.0] - 2026-11-02
Stored files spread evenly, and cleaner code. No database migration.

### Fixed
- Stored files (attachments, avatars, icons, emoji, previews and sounds) all landed in one folder. They now spread over 256 folders (ADR-0034). The first start moves existing files once, safely and resumably; a later restart continues where it stopped. Going back to 0.27.0 afterwards needs the files moved back by hand: update forward instead.

### Changed
- Internal clean-up with no visible change: guild code, HTTP route tests, the web composer, channel sidebar, dialogs and client state split into smaller modules; the web client's protocol types are now checked against the server's at build time.

## [0.27.0] - 2026-11-02
Faster, lighter and sturdier. This version migrates the database (migrations 24 to 31, with the usual automatic backup); older versions refuse it afterwards.

### Added
- Every picture the server stores (avatars, banners, server and channel icons, attachments, animated GIFs) is compressed with no visible loss: AVIF, or lossless WebP when that is smaller, each checked against a perceptual quality score (ADR-0033). Attachments take about half the space; avatars and banners about a tenth. Display P3 photos keep their colours.
- Picture attachments show a small preview in the chat and open the full picture on click; they keep their place while loading.
- `mellow-server backup` writes a consistent copy of the database and stored files while the server runs.
- `mellow-server admin recompress-images` (`--dry-run`, then `--confirm` after a recent backup) recompresses pictures stored by earlier versions, one at a time in the background.
- HTTP/2 when Mellow serves TLS itself.

### Changed
- The web client downloads about 250 KB at startup instead of 1.2 MB (brotli and gzip prepared at build time), and settings and dialogs load when opened.
- Attachments are revalidated instead of downloaded again, and a busy instance no longer breaks pictures for good.
- The web client reconnects as soon as the network comes back, and retries on its own when the instance was unreachable; a short drop of up to 2 minutes resumes without reloading.
- Read state is sent at most once a second per channel; the message and member lists redo much less work.
- Avatars are stored at 256 px and banners at 960 px wide.
- The database syncs to disk at checkpoints instead of every commit: writes are about 39 times faster on a Linux server. A process crash still loses nothing; a power cut can lose the last few seconds of messages, never the database.

### Fixed
- Reloading the page many times no longer locks you out of live updates.
- A flood of sign-in attempts from one network no longer blocks sign-ins for everyone.
- Behind a reverse proxy, connections now have the same time limits as with built-in TLS, and the server always stops cleanly.
- Several client races: late answers overwriting newer edits or members, user updates copying every message.
- Picture uploads stuck on a slow client now time out; one unreadable file no longer stops the cleanup of the others.

## [0.26.0] - 2026-11-01
Soundboard and join sounds. This version migrates the database (migration 23, with the usual automatic backup); older versions refuse it afterwards.

### Added
- Soundboard: each server holds up to 48 sounds of at most 5.2 seconds, with a name and an emoji. Add them in Server settings → Soundboard: pick any audio file your browser can read, trim it, set its volume, and Mellow uploads a small WAV.
- Web: a soundboard button in the "Voice connected" panel plays a sound to everyone in your voice channel, at most one every 2 seconds; right-click a sound to listen to it alone. Others hear it at their own "Soundboard volume" (Settings → Voice), never while deafened, and never from someone they muted for themselves; the sound's emoji shows by the player's name.
- Join sounds: choose one of a server's sounds as yours; people in the channel hear it instead of the join chime when you arrive.
- New permission **Use soundboard**, per channel, given to everyone by default (existing servers included).

### Changed
- The **Manage emoji** permission is now **Manage expressions** and also covers sounds; roles that had it keep it.

## [0.25.0] - 2026-11-01
Cleaner voices. No database migration.

### Added
- Web: Settings → Voice → Noise suppression: "Advanced" removes fans, keyboards and room noise with RNNoise, running in your browser (the default where supported), "Browser" uses the browser's own filter, or turn it off. If Advanced cannot run or stops working, Mellow falls back to the browser's filter and says why.
- Web: "Enhanced voice", off by default: Natural, Streamer, Warm or Clear presets, Bass, Mids and Treble sliders, and a compressor and limiter for a steady, clean sound. Others hear your processed voice.
- Web: "Listen to myself" in the microphone test and during a call (use headphones), and changes apply at once during a call.
- Web: third-party licence notices, linked from Settings → About.

### Changed
- Server: the web client's Content Security Policy allows WebAssembly compilation (`'wasm-unsafe-eval'`), and nothing more, for the noise suppressor (ADR-0031).

## [0.24.0] - 2026-11-01
Voice comfort. No database migration.

### Added
- Web: User settings → Voice: choose your microphone and output device (no output choice in Safari), set input and output volume up to 200 %, pick voice activity or push-to-talk (record your key, set a release delay, optional press sounds), automatic or manual input sensitivity with a live level meter, turn the browser's noise suppression on or off, and test your microphone.
- Web: changing a device or a setting applies at once during a call; an unplugged microphone falls back to the default one and comes back when plugged in again.
- Web: click someone in a voice channel to set their volume (0 to 200 %) or mute them for you only; it is remembered in this browser.
- Server: `VOICE_SLOT_ASSIGNED` tells each listener whose voice arrives on which of its receive slots.

### Notes
- Push-to-talk works while Mellow's tab has the focus, as in any browser.

## [0.23.0] - 2026-10-31
Voice channels, audio only. This version migrates the database (migration 22, with the usual automatic backup); older versions refuse it afterwards. Voice needs one UDP port (50000 by default) reachable from the internet: forward it on your router and open it in the host firewall; the Docker kit now publishes `50000:50000/udp`.

### Added
- Voice channels, on by default: create one with "Voice" in "Create channel" (optional user limit, 1 to 25), click it to join, and see who is in it, with a ring around whoever is speaking.
- Web: a "Voice connected" panel above your user card with the connection quality and a hang-up button; you stay connected while you move around Mellow. The microphone and headset buttons now work (deafening also mutes you), also with Ctrl/Cmd+Shift+M and Ctrl/Cmd+Shift+D, and soft sounds play when people join or leave. Mellow reconnects by itself after a network change, and you can join without a microphone to listen.
- New permissions **Connect** and **Speak**, per channel, given to everyone by default; without Speak, the server does not relay your voice.
- Server: an audio relay (SFU) built into the binary (ADR-0030), at most 25 people per channel and 50 per instance, voice states and speaking events on the gateway, and an optional `[voice]` section in `mellow.toml` (`enabled`, `udp_port`, `public_address`, `max_participants`).

### Changed
- Server: gateway messages may be up to 32 KiB once signed in (4 KiB before), to carry voice offers.

### Notes
- Desktop builds released so far cannot read servers that contain a voice channel.

## [0.22.0] - 2026-10-31
Message search. This version migrates the database (migration 21, with the usual automatic backup) and builds a search index of every message, which takes a few seconds per million messages; older versions refuse the database afterwards.

### Added
- Search messages in a server, or in your conversations and groups from Home: results ranked by relevance (or newest first), matching words highlighted, counts per channel and per person you can click to narrow down. Accents and capitals do not matter, and the start of a word is enough.
- Filters: `from:`, `mentions:`, `in:`, `has:file`, `has:image`, `has:link`, `has:pinned`, `before:`, `after:`, `during:`, `"exact phrase"`, `-excluded` and `word*`, suggested as you type.
- Web: the search field sits next to "Go to… Ctrl K" in the channel header (Ctrl F, or the magnifier on phones); opening a result jumps to the message, loading older history if needed.
- Server: `POST /api/v1/guilds/{id}/messages/search` and `POST /api/v1/users/@me/messages/search`.

### Changed
- Server: deleting a channel or a server deletes its messages in batches, so other people's messages are never held up for long; the request itself can take a while on a very long history.
- Server: each database connection keeps a 32 MiB page cache (at most about 160 MiB in all).

## [0.21.0] - 2026-10-30
Notifications. No database migration.

### Added
- Web: browser notifications for mentions and for messages in conversations and groups, while Mellow is open in a background tab or an unfocused window (one per channel, updated; click to open it). Turn them on from the bar that asks once, or in User settings → Notifications, where you can also hide message previews and turn the sound off. Nothing is shown in Do not disturb.
- Web: mute a server, channel, conversation or group for 15 minutes to "until I turn it back on", and choose to be notified for all messages, only mentions or nothing, from their right-click menus. Muted rows are greyed out; mentions still get through. These choices are kept in this browser.
- Web: Melli rings a little bell when something arrives, and closes its eyes in Do not disturb. The tab title shows the count, as in "(3) Mellow".

### Fixed
- Web: a blocked person's message in a group no longer counts as an unread mention.

## [0.20.0] - 2026-10-30
Custom emoji. This version migrates the database (migration 20, with the usual automatic backup); older versions refuse it afterwards.

### Added
- Custom emoji per server, still or animated (50 of each, 256 KB per picture), managed in server settings → Emoji by members with the new **Manage emoji** permission (owners and administrators have it).
- Web: type `:name:` in the composer to get suggestions; custom emoji show in messages (large when a message holds only emoji), in the emoji picker and as reactions. With reduced motion, animated emoji stay still.
- Server: `GET`/`POST /api/v1/guilds/{id}/emojis`, `PATCH`/`DELETE /api/v1/guilds/{id}/emojis/{emoji_id}`, `Guild.emojis` and the `GUILD_EMOJIS_UPDATE` event; custom reactions are keyed `:<emoji id>`.

## [0.19.0] - 2026-10-30
Interface polish. No database migration.

### Changed
- Web: "Go to…" looks like a search field with a magnifier, in the same colours; phones get a magnifier button in the chat header, and the search ignores accents ("general" finds "général").
- Web: clearer permission badges ("Sensitive" as a label with a shield, coloured Deny and Allow choices) and role chips tinted with their role's colour; the owner's chip has a crown.
- Web: the emoji picker has a category bar that follows the scroll, full keyboard navigation (arrows across categories, Home, End, Page Up, Page Down) and 44 px targets on touch screens.

## [0.18.0] - 2026-10-30
Better invites. No database migration.

### Added
- Web: choose how long an invite lasts (30 minutes to 30 days, or never) and how many people may use it (1 to 100, or no limit), in the Invite people dialog and in server settings. A new invite lasts 7 days with no use limit by default.

### Changed
- Invite codes read like `AE8C-78A9-K2QF`, shown in large in the Invite people dialog with a copy button. When joining, case, spaces and dashes do not matter, and O, I and L are read as 0, 1 and 1. Codes made before this version still work.
- Server: joining with an invite is also limited to 10 attempts per 10 minutes per account, besides the limit per address.

## [0.17.2] - 2026-10-28
No database migration.

### Fixed
- Web: a message longer than 4 000 characters failed with only "Not sent.". The composer now counts the characters left near the limit and holds a message that is too long back with a sentence saying to split it, and a message the instance refuses shows why next to "Not sent.".

## [0.17.1] - 2026-10-28
No database migration.

### Added
- `mellow-server admin set-administrator --username <name>` makes an existing account an instance administrator (`--revoke` takes it away), for example an account first created through the web sign-up.

## [0.17.0] - 2026-10-28
Who creates servers. No database migration.

### Changed
- Only instance administrators (accounts created with `mellow-server admin create-user --administrator`) can create servers, unless `mellow.toml` says `guild_creation = "everyone"`. **If other accounts on your instance should keep creating servers, add that line before updating.** This includes your own account if you did not create it with `--administrator`. Existing servers are not affected, and everyone can still join servers with an invite. In the web client, "Add a server" then offers only joining.

## [0.16.0] - 2026-10-28
Channels, categories and server creation. No database migration.

### Added
- Create categories, from the server menu or "Create channel", and give a new text channel a topic.
- Reorder channels and categories by dragging them (mouse, or a long press on a touch screen), or from their menus with Move up, Move down and Move to category. Requires Manage channels.
- Delete a channel (type its name to confirm) or a category (its channels stay), and rename a category.
- "Create a server": pick and crop an icon, start from a template (Friends, Community, Study group, Gaming or Blank) in your language, and see a live preview.
- Server: `PUT /api/v1/guilds/{id}/channels/order`, and `initial_categories` in `POST /api/v1/guilds`.

### Changed
- Channel and category names are kept as you type them, capitals and spaces included (no more lowercase with dashes). Existing names do not change.
- Server: names refuse the Unicode line and paragraph separators.

## [0.15.0] - 2026-10-28
Context menus. No database migration.

### Added
- Web: right-click, a long press on a touch screen, or Shift+F10 and the Menu key open Mellow's own menu on messages, people (member list, message authors, friends), channels, servers in the strip, conversations and groups, with the actions you are allowed to use. The browser's menu stays in text fields, on links, on selected text, and with Shift held.

### Changed
- Web: a message's More button opens the full message menu (reply, edit, copy text, pin, reactions, delete).

### Fixed
- Web: Invites in server settings created the invite for the open server instead of the server being edited.
- Dependencies: `pulldown-cmark` 0.13.5 (RUSTSEC-2026-0414; reached only through the desktop app's UI toolkit).

## [0.14.0] - 2026-10-28
Group conversations, a web client for every screen, and installing it as an app. This version migrates the database (migration 19, with the usual automatic backup); older versions refuse it afterwards.

### Added
- Group conversations of up to 10 people: a "New message" picker at Home opens a conversation with one friend or creates a group with several; anyone in a group adds their friends, renames it or leaves it; its owner removes people, and the next person takes over when the owner leaves.
- Web: install Mellow from Chrome, Edge or Android Chrome as its own app window, with its icon and colours. There is no service worker: nothing from your conversations is stored for offline use.

### Changed
- Web: every screen works from 320 px phones to large monitors, in landscape and with text at 200 %: nothing is cut off or scrolls sideways, touch targets reach 44 px, content stays clear of notches and the home indicator, the soft keyboard keeps the composer visible on Android, menus open above their button near the bottom of the screen, and long file names keep their extension.
- Server: the web app manifest is served as `application/manifest+json`, and the content security policy refuses workers (`worker-src 'none'`).

### Known limits
- Groups have no system messages yet ("Ana added Bob"). On iPhone the keyboard may still cover the composer. Not yet checked on real devices.

## [0.13.0] - 2026-10-26
Friends. This version migrates the database (migration 18, with the usual automatic backup); older versions refuse it afterwards.

### Added
- Friends: send a friend request by username, accept, ignore or cancel it, remove a friend, block and unblock; a Friends space at Home (Online, All, Pending, Blocked, Add friend) with a badge for requests waiting for you; friend and block actions in a member's profile.
- Friends can write to each other and see each other's status without sharing a server.
- Messages from people you blocked fold in chats ("2 blocked messages — Show"), also in pins and replies; a conversation with someone you blocked waits until you unblock them.

### Changed
- Direct messages open between people who share a server or are friends, unless either blocked the other; someone you block is never told, they only see the friendship or request end.

## [0.12.0] - 2026-10-26
Statuses and the user card menu. This version migrates the database (migration 17, with the usual automatic backup); older versions refuse it afterwards.

### Added
- Web: pick online, idle, do not disturb or invisible, and a custom status of up to 128 characters, from a menu on your user card, which also copies your user ID; your pick is kept across devices and reconnections.
- Web: idle, do not disturb and offline have their own shapes (crescent, bar, ring) wherever presence shows, and custom statuses appear under names in the member list.
- Server: `PUT /api/v1/users/@me/presence`; connecting clients get each online member's status and custom status. Invisible users look offline to everyone else.

### Known limits
- No automatic idle after inactivity yet. Custom statuses refuse the flags of England, Scotland and Wales (their tag characters can hide text). The desktop app shows idle and do not disturb as online.

## [0.11.0] - 2026-10-23
Unread channels and mention badges. This version migrates the database (migration 16, with the usual automatic backup); older versions refuse it afterwards.

### Added
- Web: red mention badges on channels, servers, conversations and Home, with "99+" from 100; channels you have not opened since you connected now show as unread too.
- Server: the server finds who a message mentions ("@username", or a one-word display name, outside code) among those who can see the channel, and tells each client its unread channels and mentions when it connects.

### Changed
- Web and server: a display name two people share no longer mentions either of them, so copying someone's name cannot take their mentions; "**@name**" and "||@name||" now mention.

### Known limits
- Messages sent before this version count as mentioning no one, though the web client still highlights them; reading a channel on another device clears its badge here at the next reconnection.

## [0.10.0] - 2026-10-23
Server speed under load. This version migrates the database (migration 15, with the usual automatic backup); older versions refuse it afterwards.

### Changed
- Server: writes go through a single database connection in arrival order, next to four read-only ones. Under many simultaneous actions the slowest 1 % of requests is 3 to 6 times faster and throughput is 13 to 22 % higher; a write still waiting after 5 seconds fails, as before (ADR-0024).
- Server: messages in private channels reach their readers about 4 times faster, and changing a role's permissions with 1 000 members online takes about 9 ms instead of 150 ms.

## [0.9.2] - 2026-10-23

### Fixed
- Web: confirming a message's deletion, pin or unpin, or the removal of all its reactions in their dialog now does it; the dialog closed and nothing happened (deleting worked only with Shift+click).

## [0.9.1] - 2026-10-23
Robustness and speed.

### Fixed
- Web: a deleted message could come back after a late answer, and deleting it again failed; messages are now deleted in their own channel and a message already gone counts as deleted.
- Web: deleting the focused message no longer leaves the message list out of keyboard reach, and cancelling a dialog opened from a message's actions no longer loses the focus.
- Web: no gap in a channel's history after a reconnection; the pinned messages panel loads again after one; a send on a dead connection becomes "Not sent" after 30 seconds instead of staying "Sending…".
- Server: one address trying many login names could fill the rate limiter and lock everyone out of sending and reconnecting; sign-ins, gateway connections and signed-in limits now count apart.
- Server: members past the first 1 000 of a server now show as online when you connect.
- Security: `ctutils` updated for RUSTSEC-2026-0385.

### Changed
- Web: the message list does about 85 % less work per new message, reaction or edit in a long channel, and uses 40 % less memory.
- Server: history pages load several times faster when messages have attachments.

## [0.9.0] - 2026-10-23
Channel settings and icons on the web.

### Added
- Web: channel settings, from the gear on a channel row or the channel header: rename the channel, change its topic and icon, and set who can see and use it, role by role or member by member (deny, inherit or allow each permission).
- Web: server and channel icons, cropped in a dialog (the centred square by default; drag, zoom, keyboard) and shown in the server rail, the channel list and the channel header; animated server icons move on hover or focus, never with reduced motion.
- Server: servers and text channels can have an icon, set by members who can manage the server or the channel and recorded in the moderation log. The picture is cropped to a square (centred, or the square chosen in the app) and stored small; a server icon may be an animated GIF or WebP.

## [0.8.0] - 2026-10-22
Reactions, pins, server settings, Markdown and French on the web.

### Added
- Web: the whole interface in French or English, following the browser's language; dates, times and sizes follow it too.
- Web: messages render Discord-style Markdown: bold, italic, underline, strikethrough, inline code, code blocks, quotes, spoilers, headings, lists and links.
- Server: emoji reactions on messages (one Unicode emoji each, up to 20 different ones per message) with a new "Add reactions" permission, given to everyone in new and existing servers except in channels where they cannot send messages; anyone who can read a message can join a reaction already there, and members who can manage messages can remove other people's reactions.
- Server: pinned messages, up to 50 per channel, pinned by members who can manage messages (anyone in a direct conversation) and recorded in the moderation log.
- Web: react to messages with emoji, from three quick reactions or an emoji picker searchable in English and French, and see who reacted; moderators can remove reactions.
- Web: pin and unpin messages after a confirmation, see a pin beside pinned messages, and open a channel's pinned messages from the header.
- Server settings on the web, from the server menu: rename the server, edit roles and their permissions and order, give roles, kick and ban members, revoke bans and invites, read the moderation log in your language, and delete the server (owner only).
- API: `PATCH` and `DELETE /api/v1/guilds/{guild_id}`, `GET /api/v1/guilds/{guild_id}/invites`, `DELETE /api/v1/invites/{code}`, and the `GUILD_UPDATE` gateway event. Creating and revoking invites now appear in the moderation log.

### Fixed
- Web: a deleted role no longer stays on members until the next reload.

## [0.7.0] - 2026-10-22
The Dusk layout, on the web and the desktop.

### Added
- Quick switcher: `Ctrl+K` or "Go to…" jumps to any channel, conversation or server.
- The members panel opens on demand (`Ctrl+U`) beside the conversation, or over it in narrow windows, and shows a member's profile.
- Each person gets their own avatar colour, names take their highest role's colour, and messages that mention you stand out.
- A "New" divider and a "new messages since…" bar mark what arrived since your last visit.
- Create a channel directly inside a category with its "+".
- Desktop: an Appearance section to choose the theme and reduce motion.

### Changed
- The navigator: servers, channels and your user card share one floating card, the conversation sits on its own sheet, and your card lines up with the message bar.
- Labels are in sentence case; transitions follow the Dusk motion, and stay still with reduced motion.

## [0.6.0] - 2026-10-22
Dusk, Mellow's own look.

### Changed
- A new visual identity, Dusk (ADR-0022): plum-tinted dark and light themes, apricot kept for what concerns you right now, softer nested corners, sentence-case type and more breathing room, on the web and the desktop. The new layout, French interface and transitions follow in the next releases.
- The app icon and the favicon show Melli on a dark dusk gradient tile.

## [0.5.0] - 2026-10-22
Melli on the desktop, and an app icon.

### Added
- Melli comes to the desktop app: the animated cloud lives in the Home button, worries when the connection drops and hops for unread direct messages, as on the web.
- Mellow has an app icon: Melli in the window, the macOS Dock and Finder, and the Linux app menu. The signed app installs it when it starts, so existing installs get it after their next update.

### Changed
- Melli is shown alone, without its cream tile, on the web and the desktop; the favicon too.

## [0.4.1] - 2026-10-21
File transfers hardened after the 0.4.0 audit.

### Security
- File transfers are bounded end to end: a download keeps its memory slot until its last byte is sent, uploads and downloads have separate slots, an account uploads one file at a time within a deadline, and avatar reads have their own slots. A slow or abusive client can no longer exhaust the server's memory or block everyone's transfers.
- The storage quota is checked when the upload ends, so parallel uploads cannot exceed it; slow background compression no longer takes the slot avatars and banners need.

## [0.4.0] - 2026-10-21
Profiles and files: avatars, banners, attachments, and Melli.

### Added
- Melli, Mellow's mascot, lives in the web client's Home button: a little cloud that floats, worries when the connection drops and hops for unread messages; it stays still with reduced motion. It is also the web favicon.
- Avatars and profile banners for everyone, animated ones included (GIF or WebP): Profile in the web client's user settings, shown on messages, members, conversations and the member popout. Animated pictures play on hover or focus, never with reduced motion. They are fitted to their display size and stored as lossless WebP (ADR-0021).
- Pictures sent as attachments take less disk space without losing a pixel: PNG is recompressed, animated GIF becomes animated WebP, in the background after the upload is answered.
- Attachments: share files and pictures in channels and conversations from the web client (attach button, drag and drop, paste); pictures show inline, other files as download cards; the desktop app lists them. Files are encrypted on disk, 25 MB each and 2 GiB per account by default (`maximum_attachment_bytes`, `maximum_attachment_storage_bytes_per_user`).
- My account in user settings, on desktop and on the web: change the display name, the username (with the current password) and the password (other devices are signed out). The web client gets user settings with About and Sign out.

### Security
- Photos sent as attachments lose their metadata (EXIF, GPS position, camera serial, embedded extra pictures) before anyone can download them; the orientation is kept. A JPEG whose header is too damaged to remove them is refused.
- Picture processing checks dimensions before decoding, holds at most two pictures at once and bounds memory, so a forged picture cannot exhaust the server.

## [0.3.0] - 2026-10-21
The web client, direct messages, and joining servers from the apps.

### Added
- Web client (Svelte): the instance serves it at `/`, so people can join from a browser or a phone without installing anything. Sign-in keeps the session in an HttpOnly cookie; servers, channels, messages, members and direct messages work as in the desktop app.
- Direct messages: one-to-one conversations with someone you share a server with. In the desktop app, click a member then Message; conversations are listed under Home, most recent first, with unread markers. Writing stops once you no longer share a server.
- Desktop app: create a server or join one with an invite code from the rail's `+`; the server menu gains Invite people (an invite code to copy), Create channel and Leave server.

### Security
- The web session is a `__Host-` cookie (HttpOnly, Secure, SameSite=Strict) accepted only from the instance's own origin; the gateway refuses other origins; API answers are not cacheable; built-in TLS sends HSTS. Behind a reverse proxy, keep the `Host` header (README).

## [0.2.0] - 2026-10-21
Second milestone step: server settings and account API.

### Added
- Desktop app: server settings, opened from the server menu, with a Roles section: create, rename, colour presets, permission switches with an unsaved-changes bar, move up or down, delete with confirmation; roles above the member's rank are locked.
- Accounts: change the display name, the username (with the current password) and the password (`PATCH /api/v1/users/@me`, `POST /api/v1/users/@me/password`); a password change signs out the other devices; renames reach other members live (`USER_UPDATE`).

## [0.1.1] - 2026-10-21
First update, to check the update paths end to end.

### Added
- One-line installer for the desktop app on Linux and macOS (`install.sh`): it checks the release signature when `minisign` is installed, the SHA-256 digest otherwise.

## [0.1.0] - 2026-10-20
First release (milestone M1, plus the first M2 steps).

### Added
- Server (`mellow-server`): `init`, `serve` and `admin create-user`; accounts and sessions, guilds, categories and text channels, invites, messages with replies, edits and deletes, read states, typing, presence; REST API `/api/v1` and WebSocket gateway `/gateway?v=1`; SQLCipher database encrypted at rest with pre-migration backups; built-in TLS with ACME, or running behind a reverse proxy.
- Moderation (M2): roles and their order, channel permission overwrites with hidden channels, kick and ban, audit log.
- Desktop app (`mellow-desktop`): Discord-like shell on a real instance, sign-in with the session in the OS secret store, live messages with an outbox, history pagination, message-list states, read-only channels.
- Signed releases for Linux (x86_64, aarch64), macOS (Apple Silicon) and Windows (x86_64), built in CI ([ADR-0016](docs/adr/0016-sign-releases-in-a-protected-ci-environment.md)).
- Updates: `mellow-server update` (`--check`, `--rollback`), a Docker Compose kit with `mellow-update`, and in the desktop app, User settings → About shows new versions and installs them on request ([ADR-0017](docs/adr/0017-desktop-app-updates-itself-from-signed-releases.md), [ADR-0018](docs/adr/0018-roll-back-the-executable-only-and-guard-the-install-location.md)).
