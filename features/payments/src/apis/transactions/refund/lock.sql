select t.user_id, t.plan_id, t.subscription_id, t.reference, t.gateway, t.status, t.amount_cents,
    coalesce(t.payment_type, '') as "payment_type!",
    (select coalesce(sum(r.amount_cents), 0)::bigint from refunds r
        where r.transaction_id = t.id and r.status = 'succeeded') as "refunded!"
from transactions t where t.tenant_id = $1 and t.id = $2 for update of t
