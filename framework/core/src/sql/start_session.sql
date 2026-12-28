with d as (
    insert into devices (user_id, device_uid, platform) values ($1, $2, $3)
    on conflict (user_id, device_uid) do update set platform = excluded.platform
    returning id
)
insert into sessions (id, user_id, device_id, refresh_hash, expires_at)
select $4, $1, d.id, $5, now() + interval '30 days' from d
returning id
