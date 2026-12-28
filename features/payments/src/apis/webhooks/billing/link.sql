select tenant_id, user_id, plan_id from gateway_subscriptions where gateway = 'stripe' and gateway_ref = $1
