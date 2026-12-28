with granted as (
    insert into permission_grants (tenant_id, user_id, subscription_id, permission, expires_at)
    select $1, $2, $3, g, $4 from unnest($5::text[]) as g
    on conflict (tenant_id, subscription_id, permission) do update set expires_at = excluded.expires_at
    returning user_id
)
update sessions set needs_refresh = true
where revoked_at is null and user_id in (select user_id from granted)
