update subscriptions set auto_renew = false, next_plan_id = null
where tenant_id = $1 and gateway = 'stripe' and gateway_subscription_id = $2
