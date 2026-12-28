insert into subscriptions
    (tenant_id, user_id, plan_id, status, starts_at, expires_at, gateway, gateway_subscription_id, method_id, auto_renew)
values ($1, $2, $3, 'active', now(), $4, $5, $6, $7, $8)
on conflict (tenant_id, gateway, gateway_subscription_id)
do update set status = 'active', expires_at = excluded.expires_at
returning id
