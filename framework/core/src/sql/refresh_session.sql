update sessions set refresh_hash = $2, expires_at = now() + interval '30 days', needs_refresh = false
where refresh_hash = $1 and revoked_at is null and expires_at > now()
returning id, user_id
