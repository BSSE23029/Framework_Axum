insert into gateway_subscriptions (tenant_id, user_id, plan_id, gateway) values ($1, $2, $3, 'stripe')
on conflict (tenant_id, user_id, plan_id, gateway) where not ended do update set ended = false
returning id, gateway_ref
