update sessions set needs_refresh = true where revoked_at is null and user_id = any($1)
