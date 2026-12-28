insert into transactions (tenant_id, user_id, plan_id, reference, gateway, amount_cents, currency, status,
    method_id, subscription_id, replaces_subscription_id, gateway_ref)
values ($1, $2, $3, $4, $5, $6, $7, 'pending', $8, $9, $10, $11)
on conflict (reference) do nothing
returning id
