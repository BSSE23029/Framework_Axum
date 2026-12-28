with ended as (
    delete from permission_grants where tenant_id = $1 and subscription_id = $2 returning user_id
)
update sessions set needs_refresh = true
where revoked_at is null and user_id in (select user_id from ended)
