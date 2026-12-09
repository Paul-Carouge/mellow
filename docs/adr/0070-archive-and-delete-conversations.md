# 0070. Archive and delete conversations

- Status: Accepted
- Date: 2026-12-09
- Amends: [ADR-0026](0026-group-conversations.md) (who deletes a group)

## Context
The conversation list only grew: a one-to-one conversation could not be put away, and only a group's last person leaving deleted one. The owner decided on 2026-12-09, on both clients and with the same behaviour: a small cross at the end of each conversation row (validated mockup `design/mockups/soft-anime-pass-2.html`, section 1) archives it; Shift+click on it deletes it for good, for everyone, without asking; the row's menu offers both, deletion after a danger dialog.

## Decision
- **Archiving** is each person's own choice, kept on the server so all their devices agree: one `conversation_archives` row per person and conversation (migration 0050). `DirectMessageChannel.is_archived` carries it in `Ready` and in every answer about a conversation; `PUT` / `DELETE /api/v1/conversations/{channel_id}/archive` set it (idempotent, `204`, `NOT_FOUND` for anyone not in it) and send `DIRECT_MESSAGE_CHANNEL_UPDATE` to the person's own sessions only.
- **A new message brings it back** for everyone who archived it: a trigger on `messages` deletes the conversation's archive rows in the insert's own transaction, whatever path writes the message (sends, forwards, call records). Clients apply the same rule on `MESSAGE_CREATE`, so no event is needed. Leaving or being removed from a group drops one's archive row (trigger on `direct_message_participants`).
- **Deleting** is `DELETE /api/v1/conversations/{channel_id}` (`204`). Who may is decided by the pure `domain::permissions::conversation_removal`: either person of a one-to-one conversation; in a group only its owner, anyone else getting `MISSING_PERMISSIONS` (their Shift+click and menu leave the group through the existing route instead; clients mirror the rule). Anyone not in it gets `NOT_FOUND`, as does a guild channel's id.
- **What goes**: messages first, in batches of 1 000 per short write transaction (`delete_messages_in_batches`, as for a deleted channel, ADR-0024 and ADR-0029), their cascades taking reactions, mentions, polls and votes, checklists, progress bars, call records, link preview choices and the search index entries; then, in one transaction, the conversation itself, whose cascade takes participants, the pair, the group row, read states, archives, unsent uploads and any message sent meanwhile. The sealed files of its attachments and previews are deleted after the commit, outside any transaction, unless another row still holds them (a forward elsewhere keeps its copy's file, ADR-0039). The work runs in a detached task, so a client hanging up cannot stop it half way. A file that cannot be deleted, or one uploaded during the deletion, is left to the orphan sweep.
- **Who hears of it**: every participant receives `DIRECT_MESSAGE_CHANNEL_DELETE` with a new `is_deleted_for_everyone: true` (absent, so false, for leaving or being removed), so a client says "deleted" rather than "you were removed". The call going on there ends: no one may take part any more (ADR-0062).
- **Record**: a log line with counts only (messages, files), never an id, a name or content. The guild audit log cannot hold it (its rows belong to a guild, and no moderator reads conversations), so there is no audit entry.
- **Clients**: the cross is a 24 px round pebble at the pill's end, shown on hover and on keyboard focus, its own Tab stop with a name ("Archive Ana") and a tooltip ("Archive (Shift+click: delete)", "…: leave" in a group someone else owns). Archived conversations fold under an "Archived" header at the end of the list, folded at first, their rows quiet like a muted one's; there the pebble unarchives. The menu entries are "Archive" / "Unarchive" and, for those who may, "Delete conversation". Deleting also forgets the conversation's notification choices kept on that device.

## Consequences
- One table, two triggers, three routes, one field on `DirectMessageChannel` and one on `DIRECT_MESSAGE_CHANNEL_DELETE`; older clients ignore both fields, and see a deleted conversation as one they were removed from.
- The insert trigger adds one indexed delete per message; in a guild channel it finds no row.
- The shared link preview cache (`link_previews`, keyed by link) is not the conversation's: a preview only it showed goes with the cache's expiry (24 h and the purge's grace), its picture with it. Deleting it at once could break a fetch job about to reuse it elsewhere.
- Forwards of its messages into other places stay, with their files: they are their forwarders' messages (ADR-0039).
- A large conversation holds the writer for a third of a second per thousand messages; other writes go in between.

## Alternatives considered
- **Archive state in each client** (like notification choices today): no migration, but the owner asked for the same list on every device.
- **A dedicated archive event**: the existing update event already carries the whole conversation as its reader sees it.
- **Any participant deleting a group**: a member could erase everyone's history; Discord lets only the owner.
- **Soft deletion** (hiding rows): the owner asked for everything to go, files included.
