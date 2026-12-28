select id, number, amount_cents, currency, issued_at from invoices
where tenant_id = $1 and user_id = $2 order by id desc
