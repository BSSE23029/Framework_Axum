with d as (
    update devices set push_token = null where id = $1 and user_id = $2 returning id
), untrusted as (
    delete from trusted_devices where device_id in (select id from d)
), ended as (
    update sessions set revoked_at = now() where device_id in (select id from d) and revoked_at is null
)
select id from d
