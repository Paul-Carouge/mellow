-- A link preview's site icon (ADR-0041, amendment of 2026-12-08): the icon its page names, else
-- `/favicon.ico`, made like a profile link's (64 px square, still) and sealed in the shared file
-- store (ADR-0034). It lives and goes with its preview's row; the orphan sweep frees its file.
-- Previews stored before have none.
ALTER TABLE link_previews ADD COLUMN icon_file_id INTEGER;
ALTER TABLE link_previews ADD COLUMN icon_content_type TEXT;
ALTER TABLE link_previews ADD COLUMN icon_size_bytes INTEGER
    CHECK (icon_size_bytes >= 0
        AND (icon_file_id IS NULL) = (icon_size_bytes IS NULL)
        AND (icon_file_id IS NULL) = (icon_content_type IS NULL));
