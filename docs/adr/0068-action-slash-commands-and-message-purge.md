# 0068. Action slash commands and message purge

- Status: Accepted
- Date: 2026-12-09

## Context
Mellow builds in what Discord communities get from bots. Moderators clearing a raid or a flood of spam today delete messages one by one (each with its confirmation), or ask the instance's owner to do it in SQL. Discord's moderation bots offer `/clear` (or `/purge`): delete the last N messages of a channel, optionally only one member's, those containing a word, with links or with files, or sent lately. The composer's "/" menu already opens dialogs for polls, checklists and progress bars (ADR-0043, ADR-0047); those commands create a message, while a purge acts on the channel. Deleting one message already removes its reactions, mentions, previews, polls, checklists, pins (a column), search rows (FTS5 triggers with secure-delete, ADR-0029) and attachment rows by cascade, files going with the orphan sweep (ADR-0034); a purge must do the same, on the single writer (ADR-0024), without holding it for long, and without a storm of events.

## Decision
- **Action commands in the "/" menu**: a command may act instead of writing (`effect: dialog` on the web, `SlashCommandEffect::Dialog` in client-core): it removes its "/query" and opens a dialog. It is offered only to who may run it, computed with the shared permission function (ADR-0014); the server decides again. `/clear` is the first (`Effacer` in French; `clear`, `purge` and `delete` find it in every language). Both clients show the same dialog: "How many" (1 to 500, 50 by default), "From" (a member's unique name or a display name only one person has, among the server's members and the channel's loaded authors, so someone who left can still be named), "Containing", "Sent" (any time, the last hour, 24 hours or 7 days), "Only messages with a link", "Only messages with a file", then a live count ("12 messages will be deleted", asked 400 ms after the last change) and a danger "Delete". The rules live in client-core's `purge_form` and the web's `purge-form.ts`.
- **API**: `POST /api/v1/channels/{channel_id}/messages/purge` with `{limit, author_id?, contains?, has_link, has_file, newer_than_unix_milliseconds?, dry_run}` (unknown fields refused) answers `{count}`. `dry_run` counts without deleting: the dialog's preview. `limit` is 1 to 500 (`MAXIMUM_PURGED_MESSAGES`), `contains` 1 to 100 characters, compared lowercase; a link is `http://` or `https://`, as search's `has:link`.
- **Permission**: `MANAGE_MESSAGES` with `VIEW_CHANNEL` and `READ_MESSAGE_HISTORY` in the channel, decided by `domain::permissions::may_purge_messages` (ADR-0007). No one holds it in a conversation, so purges happen in server channels only.
- **What goes**: the newest `limit` messages passing every filter, among the channel's 5 000 newest messages from the time bound on (`PURGE_SCAN_WINDOW`). The candidates are read from the `(channel_id, id)` index backwards on a reader connection, one row at a time, stopping at the `limit`-th match, so a purge that matches little never reads a whole history. Pinned messages are not spared, as Discord's bulk delete does not spare them.
- **Deleting**: by batches of 100 ids per short write transaction (`DELETE … WHERE channel_id = ? AND id IN (json_each(?)) RETURNING id`, about 30 ms of secure-delete each), nothing but SQL inside. The audit log gets one `message_bulk_delete` entry (actor; `context_id` the channel; `target_id` the author when the purge was limited to one; a `count` change with how many went, never what they said), written with the first batch that deletes something and its count raised in each later batch's transaction, so it always matches what was committed.
- **One event**: the channel's audience (ADR-0015) gets one `MESSAGE_DELETE_BULK {guild_id, channel_id, ids}` (newest first), serialised once for the fan-out. Clients take every row away in one pass, keep the others' identity and remember the ids, so a late history page never brings one back. When a later batch fails, the event still names what was committed and the request answers the error.
- **Limits**: 5 purges per minute per user, previews 30 per 30 s on their own budget, so a dialog's previews never use up the purge.

## Consequences
- A moderator can delete 500 messages in a few seconds of writer time spread over five transactions, with one line in the moderation log and one event per viewer.
- Older clients skip `MESSAGE_DELETE_BULK` and keep showing the rows until they load the channel again; older moderation logs show an unknown action.
- A filter that matches only messages older than the 5 000 newest finds nothing: the dialog's live count says so before anything is deleted.
- A file of a purged message stays on disk until the orphan sweep, as for a single deletion.
- `/clear` reads the history it deletes; a moderator without `READ_MESSAGE_HISTORY` is not offered it.

## Alternatives considered
- **Many `MESSAGE_DELETE` events**: up to 500 frames per viewer, each a re-render; one bulk event is cheaper on the server and the clients.
- **One transaction for the whole purge**: 500 secure-deletes hold the writer for about 150 ms in a database of a million messages; batches of 100 let sends go in between.
- **Filtering in SQL with `LIKE`**: SQLite folds only ASCII case, so "ÉTÉ" would not find "été"; reading candidates row by row and filtering in the domain costs the same index walk and keeps the rule a pure, tested function.
- **No scan window**: a filter matching nothing would read and decrypt a channel's whole history on every preview.
- **Message ids instead of filters (Discord's `bulk-delete`)**: clients would have to load and filter the history themselves, and could not name messages they have not loaded.
- **Deleting a member's recent messages at kick or ban in the same change**: it reuses this path across every channel of the server and changes both moderation dialogs; left for a follow-up.
