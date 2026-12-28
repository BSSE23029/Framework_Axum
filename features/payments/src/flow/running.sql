select id from subscriptions
where tenant_id = $1 and user_id = $2 and plan_id = $3 and gateway = $4 and status = 'active' and expires_at > now()
    and coalesce(gateway_subscription_id, '') not like 'sub!_%' escape '!'
order by id desc limit 1 for update
