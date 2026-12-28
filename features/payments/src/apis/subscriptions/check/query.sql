select exists (
    select 1 from permission_grants
    where tenant_id = $1 and user_id = $2 and permission = $3 and expires_at > now()
) as "active!"
