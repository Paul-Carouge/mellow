-- Sites recorded without an icon are asked again at once: their icon may be a bitmap ICO or a
-- larger PNG named after a small ICO, which the server could not read before (ADR-0050).
UPDATE profile_link_icons SET refresh_after_unix_milliseconds = 0 WHERE file_id IS NULL;
