select exists (
    select 1 from subscriptions
    where tenant_id = $1 and user_id = $2 and plan_id = $3 and status = 'active' and auto_renew and expires_at > now()
) as "live!"
