with u as (update users set password_hash = $2 where id = $1 returning id)
update sessions set revoked_at = now() where user_id in (select id from u) and id <> $3 and revoked_at is null
