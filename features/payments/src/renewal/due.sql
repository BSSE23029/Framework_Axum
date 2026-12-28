select s.id, s.tenant_id, s.user_id, s.expires_at, coalesce(s.next_plan_id, s.plan_id) as "plan_id!",
    p.price_cents, p.currency, m.id as method_id, m.customer_ref as "customer!", m.method_ref as "card!"
from subscriptions s
join payment_plans p on p.id = coalesce(s.next_plan_id, s.plan_id) and p.tenant_id = s.tenant_id
join payment_methods m on m.id = s.method_id and m.tenant_id = s.tenant_id
where s.status = 'active' and s.auto_renew and m.active and m.gateway = 'authorize_net'
    and m.customer_ref is not null and m.method_ref is not null
    and s.expires_at <= now() and s.expires_at > now() - interval '2 days'
