insert into transactions (tenant_id, user_id, plan_id, reference, gateway, gateway_ref, amount_cents, currency, status)
values ($1, $2, $3, $4, 'apple', $5, $6, $7, 'pending')
on conflict (reference) do nothing
returning id
