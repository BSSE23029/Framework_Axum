select gateway_subscription_id from subscriptions
where tenant_id = $1 and user_id = $2 and id = $3 and status = 'active'
