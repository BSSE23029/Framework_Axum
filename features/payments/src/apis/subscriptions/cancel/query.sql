update subscriptions set auto_renew = false, next_plan_id = null
where tenant_id = $1 and user_id = $2 and id = $3 and status = 'active'
returning id, plan_id, status, starts_at, expires_at, auto_renew
