insert into refunds (tenant_id, transaction_id, amount_cents, reason, refunded_by)
values ($1, $2, $3, $4, $5) returning id
