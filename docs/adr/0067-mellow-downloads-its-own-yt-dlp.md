# 0067. The desktop client downloads its own yt-dlp for YouTube videos

- Status: Accepted
- Date: 2026-12-09
- Amends: [ADR-0063](0063-native-youtube-playback-on-the-desktop.md) (extractors)

## Context
ADR-0063 plays YouTube videos in their card with yt-dlp when it is installed and `rustypipe` otherwise. Without a PO token, YouTube serves `rustypipe`'s only working client (iOS) about the first megabyte of a track, then answers 403 to every later range: measured again on 2026-12-09 on Windows, a 720p track's first 8 MiB range is served, every range from 8 MiB on is refused, the picture decoder fails and the card says it cannot play after about a second of sound. Almost no reader has yt-dlp installed, so YouTube cards were broken for nearly everyone. The owner chose, on 2026-12-09, that Mellow fetches yt-dlp itself, on the condition that videos are streamed and never fill the disk.

## Decision
- **Mellow's own copy**: when no yt-dlp is installed in the folders ADR-0063 lists, the first YouTube play downloads yt-dlp's official standalone build (a single executable, no Python needed) from its latest GitHub release (`https://github.com/yt-dlp/yt-dlp/releases/latest/download/<asset>`: `yt-dlp.exe`, `yt-dlp_arm64.exe`, `yt-dlp_linux`, `yt-dlp_linux_aarch64`), with the release's `SHA2-256SUMS`. The build is kept only when its SHA-256 matches the line for its asset; HTTPS only, 64 MiB at most for the build and 64 KiB for the sums, two minutes at most. It is written beside its place and renamed, so a copy is whole or absent, in `<local data>/mellow/tools/` (shared by the profiles; mode 700 on Linux). One download at a time: plays pressed together wait for the same one.
- **Updates**: once a day at most, before a play, the copy runs `yt-dlp --ignore-config --no-cache-dir -U` (its own update, which checks the release's sums the same way), 90 s at most, without a console window. The check is stamped before it runs, so a failing update is tried again the next day, not at every play.
- **An installed yt-dlp still wins**: the reader's own install is used and nothing is downloaded. When the download fails (offline, GitHub unreachable, a mismatch), the play falls back to `rustypipe` as before.
- **Streaming only**: the copy runs exactly as ADR-0063 runs an installed yt-dlp (`-J`, no cookie, no cache, its JavaScript runtime's cache in a removed temporary folder). Tracks are read in HTTP ranges into memory (`remote_file`); no video, sound or picture is written to disk. The copy and its stamp (about 23 MB) are the only files.
- **Platforms**: Linux and Windows, where cards play YouTube; macOS still opens the link (ADR-0063).

## Consequences
- YouTube cards play on a fresh install: on Windows, the first play took 10.2 s from the press to the tracks (download, 2.5 s of yt-dlp, YouTube's 6 s wait), and a 720p H.264 track then decoded 95 pictures in 10 s; later plays skip the download.
- About 23 MB in the local data folder, and one request to GitHub a day while YouTube videos are played. GitHub sees the reader's address.
- Trust: the build is trusted as far as GitHub's TLS and yt-dlp's release are; the sums come from the same release, so they catch a damaged or truncated download, not a compromised release. yt-dlp's own `-U` has the same model. Its GPG signature (`SHA2-256SUMS.sig`) is not checked: that needs an OpenPGP implementation in the client.
- Mellow runs a program downloaded at run time. It runs with the reader's rights, with the same arguments, limits and environment as an installed yt-dlp.
- New dependencies of the desktop client on Linux and Windows: `reqwest` and `sha2`, both already in the workspace.

## Alternatives
- **Ask readers to install yt-dlp**: what ADR-0063 did; nearly nobody does, so cards stayed broken.
- **Bundle yt-dlp in Mellow's packages**: about 23 MB more per package, out of date within days (YouTube changes often), and its own updates would need Mellow's updater.
- **`rustypipe-botguard` for PO tokens**: another GPL binary to package and follow, and `rustypipe` 0.11.4 can no longer use its other clients.
- **Check the GPG signature**: worth it later if an OpenPGP crate enters the workspace for another reason.
