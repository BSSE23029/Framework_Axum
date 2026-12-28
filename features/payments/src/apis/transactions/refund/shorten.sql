update subscriptions s set expires_at = s.expires_at - make_interval(days => p.duration_days)
from payment_plans p, payment_plans kept
where s.tenant_id = $1 and s.id = $2 and p.tenant_id = $1 and p.id = $3
    and kept.tenant_id = $1 and kept.id = s.plan_id
returning s.expires_at, kept.grants
