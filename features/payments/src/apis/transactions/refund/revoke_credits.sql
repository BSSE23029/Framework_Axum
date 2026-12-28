insert into credit_ledger (tenant_id, user_id, subscription_id, delta, reason)
select $1, $2, $3, -least(p.credits, b.balance), 'refund'
from payment_plans p,
    (select coalesce(sum(delta), 0)::bigint as balance from credit_ledger where tenant_id = $1 and user_id = $2) b
where p.tenant_id = $1 and p.id = $4 and least(p.credits, b.balance) > 0
