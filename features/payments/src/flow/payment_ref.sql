insert into payment_refs (reference, tenant_id, user_id, gateway, gateway_ref)
values ($1, $2, $3, $4, $5) on conflict do nothing
