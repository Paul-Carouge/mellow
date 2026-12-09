-- Conversations each participant archived (ADR-0070): their own choice, kept on the server so it
-- is the same on all their devices. A row goes with the conversation, with the person, when they
-- leave a group, and when any new message arrives in the conversation.
CREATE TABLE conversation_archives (
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    user_id INTEGER NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    PRIMARY KEY (channel_id, user_id)
) STRICT, WITHOUT ROWID;

-- The ON DELETE CASCADE from users.
CREATE INDEX conversation_archives_by_user_id ON conversation_archives (user_id);

-- A new message brings the conversation back among everyone's recent ones. The delete looks rows
-- up by the primary key's first column; guild channels never have any.
CREATE TRIGGER messages_unarchive_their_conversation AFTER INSERT ON messages
BEGIN
    DELETE FROM conversation_archives WHERE channel_id = new.channel_id;
END;

-- Someone who leaves a group, or is removed from it, takes their archive with them.
CREATE TRIGGER direct_message_participants_drop_their_archive
AFTER DELETE ON direct_message_participants
BEGIN
    DELETE FROM conversation_archives
    WHERE channel_id = old.channel_id AND user_id = old.user_id;
END;
