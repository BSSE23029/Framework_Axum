select id, coalesce(next_plan_id, plan_id) as "plan_id!" from subscriptions
where tenant_id = $1 and gateway = 'stripe' and gateway_subscription_id = $2 for update
