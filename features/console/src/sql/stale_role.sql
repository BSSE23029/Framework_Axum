update sessions set needs_refresh = true
where revoked_at is null and user_id in (select user_id from user_roles where role_id = $1 and active)
