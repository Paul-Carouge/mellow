-- The Opus bitrate a voice channel's voices are sent at (ADR-0066), in bits per second, set by the
-- channel's managers. NULL means the default (64 kbit/s), so existing channels need no update.
ALTER TABLE channels ADD COLUMN bitrate INTEGER CHECK (bitrate BETWEEN 24000 AND 128000);
