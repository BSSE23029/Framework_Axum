update gateway_subscriptions set ended = true where gateway = 'stripe' and gateway_ref = $1
