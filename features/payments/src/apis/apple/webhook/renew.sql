with renewed as (
    insert into subscriptions (tenant_id, user_id, plan_id, status, starts_at, expires_at, gateway, gateway_subscription_id)
    select $1, $2, p.id, $3, now(), $4, 'apple', $5
    from payment_plans p where p.tenant_id = $1 and p.apple_product_id = $6
    on conflict (tenant_id, gateway, gateway_subscription_id)
    do update set status = excluded.status, expires_at = excluded.expires_at
    returning id, plan_id
)
select r.id as "id!", p.grants as "grants!" from renewed r join payment_plans p on p.id = r.plan_id
