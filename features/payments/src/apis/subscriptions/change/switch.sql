update subscriptions set plan_id = $3, next_plan_id = null where tenant_id = $1 and id = $2
returning expires_at
